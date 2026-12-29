use cpal::platform::{WasapiDevice as Device, WasapiHost, WasapiStream as Stream};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const RATE: u32 = 16_000;
const FRAME: usize = 320; // 20 ms
const SILENCE_FRAMES: usize = 9; // 180 ms
type Packet = Result<[f32; FRAME], String>;

fn loopback<T: SizedSample>(
    device: &Device,
    config: &StreamConfig,
    tx: SyncSender<Packet>,
    overflow: Arc<AtomicBool>,
) -> Result<Stream, String>
where
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    let rate = config.sample_rate.0;
    let mut frame = [0.0; FRAME];
    let (mut pos, mut weight, mut sum) = (0, 0, 0.0);
    let errors = tx.clone();

    // CPAL uses WASAPI loopback when opening a render endpoint for input.
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                for samples in data.chunks_exact(channels) {
                    let mono = samples.iter().map(|&x| f32::from_sample_(x)).sum::<f32>()
                        / channels as f32;
                    // Integrate fractional sample intervals across callbacks (e.g. 44.1 kHz).
                    let mut left = RATE;
                    while left > 0 {
                        let n = left.min(rate - weight);
                        sum += mono * n as f32;
                        weight += n;
                        left -= n;
                        if weight == rate {
                            frame[pos] = sum / rate as f32;
                            pos += 1;
                            sum = 0.0;
                            weight = 0;
                            if pos == FRAME {
                                if tx.try_send(Ok(frame)).is_err() {
                                    overflow.store(true, Ordering::Release);
                                }
                                pos = 0;
                            }
                        }
                    }
                }
            },
            move |e| {
                let _ = errors.try_send(Err(format!("系统音频采集中断：{e}")));
            },
            None,
        )
        .map_err(|e| format!("无法打开系统音频回环：{e}"))
}

pub fn run(
    stop: &AtomicBool,
    previews: bool,
    mut send: impl FnMut(Vec<f32>, bool) -> Result<(), String>,
) -> Result<(), String> {
    // Keep the model on its owning thread. Capture can close even during inference.
    let done = AtomicBool::new(false);
    let queue = Mutex::new(VecDeque::<(Vec<f32>, bool)>::with_capacity(2));
    std::thread::scope(|scope| {
        // The channel only wakes the receiver. Coalesce previews before inference.
        let (tx, rx) = sync_channel(1);
        let worker = scope.spawn(|| {
            let result = collect(stop, &done, previews, |audio, preview| {
                let mut jobs = queue.lock().unwrap();
                if jobs.back().is_some_and(|job| job.1) {
                    jobs.pop_back();
                }
                if (preview || audio.is_empty()) && !jobs.is_empty() {
                    return;
                }
                if jobs.len() == 2 {
                    jobs.pop_front();
                    eprintln!("实时识别积压，已跳过最早的待处理句子。");
                }
                jobs.push_back((audio, preview));
                let _ = tx.try_send(());
            });
            done.store(true, Ordering::Release);
            drop(tx);
            result
        });
        for () in rx {
            while !stop.load(Ordering::Relaxed) && !done.load(Ordering::Acquire) {
                let Some((audio, preview)) = queue.lock().unwrap().pop_front() else {
                    break;
                };
                if let Err(error) = send(audio, preview) {
                    done.store(true, Ordering::Release);
                    return Err(error);
                }
            }
        }
        worker.join().map_err(|_| "音频采集线程意外退出")?
    })
}

fn open(device: &Device, tx: SyncSender<Packet>, flag: Arc<AtomicBool>) -> Result<Stream, String> {
    let output = device
        .default_output_config()
        .map_err(|e| format!("无法读取播放设备格式：{e}"))?;
    let config = output.config();
    match output.sample_format() {
        SampleFormat::F32 => loopback::<f32>(device, &config, tx, flag),
        SampleFormat::I16 => loopback::<i16>(device, &config, tx, flag),
        SampleFormat::I32 => loopback::<i32>(device, &config, tx, flag),
        SampleFormat::I64 => loopback::<i64>(device, &config, tx, flag),
        SampleFormat::U8 => loopback::<u8>(device, &config, tx, flag),
        other => Err(format!("不支持的播放设备格式：{other}")),
    }
}

fn collect(
    stop: &AtomicBool,
    done: &AtomicBool,
    previews: bool,
    mut submit: impl FnMut(Vec<f32>, bool),
) -> Result<(), String> {
    let host = WasapiHost::new().map_err(|e| e.to_string())?;
    let stopped = || stop.load(Ordering::Relaxed) || done.load(Ordering::Acquire);
    let mut retrying = false;
    let mut started = false;
    while !stopped() {
        let (tx, rx) = sync_channel(15);
        let overflow = Arc::new(AtomicBool::new(false));
        let connect = || {
            let device = host.default_output_device().ok_or("未找到默认播放设备")?;
            let stream = open(&device, tx, overflow.clone())?;
            if !stopped() {
                stream
                    .play()
                    .map_err(|e| format!("无法启动系统音频采集：{e}"))?;
            }
            Ok::<_, String>((device, stream))
        };
        let (device, stream) = match connect() {
            Ok(pair) => pair,
            Err(e) if !started => return Err(e),
            Err(e) => {
                if !retrying {
                    eprintln!("{e}，等待播放设备恢复。");
                    retrying = true;
                }
                std::thread::sleep(Duration::from_millis(120));
                continue;
            }
        };
        started = true;
        retrying = false;
        let connected = Instant::now();
        let mut checked = connected;
        let frames = std::iter::from_fn(|| {
            if stopped() {
                return None;
            }
            // WasapiDevice compares endpoint IDs, including identically named devices.
            if checked.elapsed() >= Duration::from_millis(120) {
                checked = Instant::now();
                if host.default_output_device().as_ref() != Some(&device) {
                    return None;
                }
            }
            if overflow.load(Ordering::Acquire) {
                eprintln!("采集缓冲区已满，丢弃不完整片段并重新同步。");
                return None;
            }
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(Ok(frame)) => Some(Some(frame)),
                Err(RecvTimeoutError::Timeout) => Some(None),
                Ok(Err(e)) => {
                    eprintln!("{e}，正在重新连接。");
                    None
                }
                Err(RecvTimeoutError::Disconnected) => {
                    eprintln!("系统音频已断开，正在重新连接。");
                    None
                }
            }
        });
        split(frames, previews, &mut |samples, preview, _| {
            submit(samples, preview)
        });
        drop(stream);
        if previews && !stopped() {
            submit(Vec::new(), false);
        }
        // A driver can accept play() and immediately fail on the audio thread.
        if !stopped() && connected.elapsed() < Duration::from_millis(120) {
            std::thread::sleep(Duration::from_millis(120));
        }
    }
    Ok(())
}

// Offline recognizers without segment timestamps use the same pause boundaries
// as live capture. Flush the last phrase, but never extend its timestamp past EOF.
pub fn utterances(audio: &[f32]) -> Vec<std::ops::Range<usize>> {
    let mut ranges = Vec::new();
    let frames = audio
        .chunks(FRAME)
        .map(|chunk| {
            let mut frame = [0.0; FRAME];
            frame[..chunk.len()].copy_from_slice(chunk);
            Some(frame)
        })
        .chain(std::iter::repeat_n(Some([0.0; FRAME]), SILENCE_FRAMES));
    split(frames, false, &mut |samples, _, end| {
        let start = end - samples.len();
        ranges.push(start..end.min(audio.len()));
    });
    ranges
}

fn split(
    frames: impl Iterator<Item = Option<[f32; FRAME]>>,
    previews: bool,
    submit: &mut impl FnMut(Vec<f32>, bool, usize),
) {
    let mut offset = 0;
    let mut segment = Vec::new();
    let (mut active, mut quiet, mut silent) = (0usize, 0, 0);
    let mut last_sound = Instant::now();
    for packet in frames {
        match packet {
            Some(frame) => {
                offset += FRAME;
                let power = frame.iter().map(|x| x * x).sum::<f32>() / FRAME as f32;
                segment.extend_from_slice(&frame);
                if power >= 1e-6 {
                    active += 1;
                    quiet = 0;
                    silent = 0;
                    last_sound = Instant::now();
                } else if active == 0 {
                    // Keep 160 ms of lead-in for soft syllables.
                    if segment.len() > 8 * FRAME {
                        segment.drain(..FRAME);
                    }
                    continue;
                } else {
                    quiet += 1;
                    silent = if power < 1e-8 { silent + 1 } else { 0 };
                    if silent == 0 {
                        last_sound = Instant::now();
                    }
                }
                let long_pause = segment.len() >= 3 * RATE as usize && silent >= 5;
                if !long_pause
                    && silent < SILENCE_FRAMES
                    && quiet < 20
                    && segment.len() < 5 * RATE as usize
                {
                    if previews
                        && ((quiet == 0 && active >= 10 && (active - 10).is_multiple_of(12))
                            || (quiet == 3 && active >= 9))
                    {
                        submit(segment.clone(), true, offset);
                    }
                    continue;
                }
            }
            // WASAPI may stop delivering packets when the player pauses.
            None => {
                if active == 0
                    || last_sound.elapsed() < Duration::from_millis(20 * SILENCE_FRAMES as u64)
                {
                    continue;
                }
            }
        }
        if active >= 5 {
            submit(std::mem::take(&mut segment), false, offset);
        } else {
            segment.clear();
        }
        active = 0;
        quiet = 0;
        silent = 0;
    }
}
