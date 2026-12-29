use std::{
    io::{BufRead, BufReader, Read},
    os::windows::process::CommandExt,
    path::{Component, Path, Prefix},
    process::{Command, Stdio},
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

const RATE: usize = 16_000;
const WINDOW: usize = 30 * RATE;

fn duration_ms(line: &str) -> Option<f64> {
    let time = line
        .trim_start()
        .strip_prefix("Duration: ")?
        .split_once(',')?
        .0;
    let mut fields = time.split(':');
    let hours: f64 = fields.next()?.parse().ok()?;
    let minutes: f64 = fields.next()?.parse().ok()?;
    let seconds: f64 = fields.next()?.parse().ok()?;
    let ms = ((hours * 60.0 + minutes) * 60.0 + seconds) * 1000.0;
    (ms > 0.0).then_some(ms)
}

// 在 25–29 秒间找能量最低的 200 ms，从中点切开，保留两侧的语音。
fn split_at_pause(samples: &[f32]) -> usize {
    const FRAME: usize = RATE / 5;
    let (index, _) = samples[25 * RATE..29 * RATE]
        .chunks_exact(FRAME)
        .enumerate()
        .map(|(i, frame)| (i, frame.iter().map(|s| s * s).sum::<f32>()))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    25 * RATE + index * FRAME + FRAME / 2
}

pub fn run(
    runtime: &Path,
    input: &Path,
    stop: &AtomicBool,
    mut send: impl FnMut(u64, Vec<f32>, Option<f64>) -> Result<(), String>,
) -> Result<(), String> {
    let local = matches!(input.components().next(), Some(Component::Prefix(p))
        if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)));
    if !local || !input.is_file() {
        return Err("请选择本机上的音频或视频文件".into());
    }
    let mut child = Command::new(runtime.join("ffmpeg/ffmpeg.exe"))
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .args([
            "-nostdin",
            "-hide_banner",
            "-nostats",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(input)
        .args([
            "-map",
            "0:a:0",
            "-af",
            "aresample=16000:async=1:first_pts=0",
            "-ac",
            "1",
            "-f",
            "f32le",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("无法启动 FFmpeg：{e}"))?;
    let mut audio = child.stdout.take().unwrap();
    let info = child.stderr.take().unwrap();
    let duration = OnceLock::new();
    std::thread::scope(|scope| {
        // 持续排空 stderr，防止缓冲区塞满导致解码阻塞。只提取时长。
        scope.spawn(|| {
            for line in BufReader::new(info).split(b'\n').map_while(Result::ok) {
                if let Some(ms) = duration_ms(&String::from_utf8_lossy(&line)) {
                    let _ = duration.set(ms);
                }
            }
        });

        let mut offset_ms = 0;
        let mut samples = Vec::with_capacity(WINDOW);
        let mut bytes = Vec::with_capacity(WINDOW * 4);
        let result = (|| {
            while !stop.load(Ordering::Relaxed) {
                bytes.clear();
                audio
                    .by_ref()
                    .take(((WINDOW - samples.len()) * 4) as u64)
                    .read_to_end(&mut bytes)
                    .map_err(|e| format!("读取音频失败：{e}"))?;
                samples.extend(
                    bytes
                        .chunks_exact(4)
                        .map(|b| f32::from_le_bytes(b.try_into().unwrap())),
                );
                if samples.is_empty() || stop.load(Ordering::Relaxed) {
                    break;
                }
                let tail = if samples.len() == WINDOW {
                    samples.split_off(split_at_pause(&samples))
                } else {
                    Vec::new()
                };
                let end_ms = offset_ms + (samples.len() * 1000 / RATE) as u64;
                let progress = duration
                    .get()
                    .map(|ms| (100.0 * end_ms as f64 / ms).min(100.0));
                send(offset_ms, samples, progress)?;
                offset_ms = end_ms;
                samples = tail;
            }
            Ok::<(), String>(())
        })();
        if result.is_err() || stop.load(Ordering::Relaxed) {
            let _ = child.kill();
        }
        let status = child
            .wait()
            .map_err(|e| format!("等待 FFmpeg 退出失败：{e}"))?;
        result?;
        if !stop.load(Ordering::Relaxed) && (!status.success() || offset_ms == 0) {
            return Err("未能解码音轨，请检查文件是否损坏或包含可播放的声音".into());
        }
        Ok(())
    })
}
