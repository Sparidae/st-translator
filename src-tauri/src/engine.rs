use crate::{Settings, capture, decode, models, translate::Translator};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{BufWriter, ErrorKind, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

#[derive(Clone, Serialize, Deserialize)]
pub struct Line {
    #[serde(default)]
    id: u64,
    start: u64,
    end: u64,
    #[serde(default)]
    source: String,
    #[serde(default)]
    preview: bool,
    original: String,
    translation: String,
}

fn timestamp(ms: u64) -> String {
    format!(
        "{:02}:{:02}:{:02},{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

pub fn export(input: &Path, settings: &Settings, lines: &[Line]) -> Result<PathBuf, String> {
    if lines.is_empty() {
        return Err("没有识别到语音，请确认音轨和源语言。".into());
    }
    let stem = input.file_stem().unwrap().to_string_lossy();
    let mut n = 0;
    let (path, file) = loop {
        let suffix = if n == 0 {
            String::new()
        } else {
            format!(" ({n})")
        };
        let path = input.with_file_name(format!(
            "{stem}.{}{suffix}.{}",
            settings.target, settings.format
        ));
        match File::create_new(&path) {
            Ok(f) => break (path, f),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(format!("无法在原文件目录创建字幕：{e}")),
        }
    };
    let mut out = BufWriter::new(file);
    let result = (|| {
        for (i, line) in lines.iter().enumerate() {
            let Line {
                start,
                end,
                original,
                translation,
                ..
            } = line;
            let dual = settings.bilingual && original != translation;
            if settings.format == "lrc" {
                write!(
                    out,
                    "[{:02}:{:02}.{:02}]",
                    start / 60_000,
                    start / 1000 % 60,
                    start / 10 % 100
                )?;
                if dual {
                    write!(out, "{original}  /  ")?;
                }
                writeln!(out, "{translation}")?;
            } else {
                writeln!(
                    out,
                    "{}\n{} --> {}",
                    i + 1,
                    timestamp(*start),
                    timestamp(*end)
                )?;
                if dual {
                    writeln!(out, "{original}")?;
                }
                writeln!(out, "{translation}\n")?;
            }
        }
        out.flush()
    })();
    if let Err(e) = result {
        drop(out);
        let _ = std::fs::remove_file(path);
        return Err(format!("字幕写入失败：{e}"));
    }
    Ok(path)
}

enum Recognizer {
    Whisper(whisper_rs::WhisperState),
    Vulkan(crate::whisper_gpu::WhisperGpu),
    Onnx(crate::sense::Sense),
}

pub fn run(
    runtime: &Path,
    weights: &Path,
    input: Option<&Path>,
    settings: &Settings,
    stop: &AtomicBool,
    on_line: impl Fn(&Line) + Sync,
    progress: impl Fn(Option<f64>),
) -> Result<Vec<Line>, String> {
    let live = input.is_none();
    let mut translator = if settings.source == settings.target {
        None
    } else {
        Some(Translator::new(
            runtime,
            &models::path(weights, &settings.mt)?,
            live,
            settings.device == "vulkan",
            settings.mt == "zhiyi",
            settings.terms(&settings.target)?,
        )?)
    };
    let model = models::path(weights, &settings.asr)?;
    let gpu = settings.asr_device == "gpu";
    let mut recognizer = match settings.asr.as_str() {
        "sense" | "reazon" => {
            let mut asr = crate::sense::Sense::new(
                runtime,
                &model,
                &settings.source,
                gpu,
                settings.asr == "reazon",
            )?;
            if live {
                progress(None);
                return stream(
                    |audio| asr.transcribe(audio),
                    translator,
                    settings,
                    stop,
                    &on_line,
                );
            }
            Recognizer::Onnx(asr)
        }
        _ if gpu => {
            let mut asr =
                crate::whisper_gpu::WhisperGpu::new(runtime, &model, &settings.source, live)?;
            if live {
                progress(None);
                return stream(
                    |audio| {
                        let parts = asr.transcribe(audio)?;
                        let lang = parts.first().map(|p| p.2.clone()).unwrap_or_default();
                        Ok((
                            lang,
                            parts.into_iter().map(|p| p.3).collect::<Vec<_>>().join(" "),
                        ))
                    },
                    translator,
                    settings,
                    stop,
                    &on_line,
                );
            }
            Recognizer::Vulkan(asr)
        }
        _ => {
            let mut params = WhisperContextParameters::default();
            params.use_gpu(false);
            let ctx = WhisperContext::new_with_params(&model, params)
                .map_err(|e| format!("语音模型加载失败：{e}"))?;
            Recognizer::Whisper(ctx.create_state().map_err(|e| e.to_string())?)
        }
    };
    let mut lines = Vec::new();
    let mut id = 0;
    let mut language = Language::default();
    let mut process = |offset: u64, mut audio: Vec<f32>| -> Result<(), String> {
        let duration = audio.len() as u64 / 16;
        if duration < 100 || !audio.iter().any(|x| x.abs() >= 0.001) {
            return Ok(());
        }
        let segments = match &mut recognizer {
            Recognizer::Onnx(asr) => {
                let mut segments = Vec::new();
                for range in capture::utterances(&audio) {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let (lang, text) = asr.transcribe(&audio[range.clone()])?;
                    segments.push((range.start as u64 / 16, range.end as u64 / 16, lang, text));
                }
                segments
            }
            Recognizer::Vulkan(asr) => asr.transcribe(&audio)?,
            Recognizer::Whisper(state) => {
                if audio.len() < 16000 {
                    audio.resize(16000, 0.);
                }
                let threads = models::cpu_threads();
                let mut p = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
                p.set_language(Some(&settings.source));
                // Kotoba's distilled decoder repeats short phrases with the smaller context.
                let minimum = if settings.asr == "kotoba" { 768 } else { 320 };
                p.set_audio_ctx((duration.div_ceil(20) + 100).clamp(minimum, 1500) as i32);
                p.set_n_threads(threads as i32);
                p.set_no_context(true);
                p.set_print_progress(false);
                p.set_print_realtime(false);
                p.set_print_timestamps(false);
                p.set_print_special(false);
                p.set_suppress_nst(true);
                if live {
                    p.set_single_segment(true);
                    p.set_temperature_inc(0.0);
                }
                state
                    .full(p, &audio)
                    .map_err(|e| format!("语音识别失败：{e}"))?;
                let lang =
                    whisper_rs::get_lang_str(state.full_lang_id_from_state()).unwrap_or("auto");
                let mut segments = Vec::new();
                for segment in state.as_iter() {
                    if segment.no_speech_probability() > 0.8 {
                        continue;
                    }
                    let text = segment
                        .to_str_lossy()
                        .map_err(|e| e.to_string())?
                        .trim()
                        .to_owned();
                    segments.push((
                        segment.start_timestamp().max(0) as u64 * 10,
                        segment.end_timestamp().max(0) as u64 * 10,
                        lang.to_owned(),
                        text,
                    ));
                }
                segments
            }
        };
        for (start, end, lang, original) in segments {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let end = end.min(duration);
            if original.is_empty() || (!live && end <= start) {
                continue;
            }
            let source = if settings.source == "auto" {
                lang.as_str()
            } else {
                &settings.source
            };
            id += 1;
            let mut line = Line {
                id,
                start: offset + start,
                end: offset + end,
                source: if live && settings.source == "auto" {
                    language
                        .observe(source, &original, duration, false)
                        .unwrap()
                } else {
                    source.to_owned()
                },
                preview: live,
                original,
                translation: String::new(),
            };
            if live {
                on_line(&line);
            }
            translate_line(&mut translator, &mut line, settings, stop, &on_line)?;
            line.preview = false;
            if let Some(mt) = &mut translator {
                mt.remember(&line.source, &line.original, &line.translation);
            }
            if !stop.load(Ordering::Relaxed) {
                on_line(&line);
                if (!live || settings.save_history) && !line.translation.is_empty() {
                    lines.push(line);
                }
            }
        }
        Ok(())
    };
    progress(None);
    if let Some(path) = input {
        decode::run(runtime, path, stop, |start, audio, percent| {
            process(start, audio)?;
            progress(percent);
            Ok(())
        })?;
    } else {
        capture::run(stop, false, |audio, _| process(0, audio))?;
    }
    Ok(lines)
}

fn translate_line(
    translator: &mut Option<Translator>,
    line: &mut Line,
    settings: &Settings,
    stop: &AtomicBool,
    on_line: &impl Fn(&Line),
) -> Result<(), String> {
    if line.original.is_empty() {
        return Ok(());
    }
    line.translation = match translator {
        Some(mt) => mt.translate(&line.original, &line.source, &settings.target, |part| {
            if !stop.load(Ordering::Relaxed) {
                on_line(&Line {
                    preview: true,
                    translation: part.to_owned(),
                    ..line.clone()
                });
            }
        })?,
        None => line.original.clone(),
    };
    Ok(())
}

// Keep the confirmed language across utterances. Short conflicting drafts are
// withheld until there is enough evidence instead of changing the label every frame.
#[derive(Default)]
struct Language {
    current: String,
    candidate: String,
    count: u8,
}

impl Language {
    fn observe(&mut self, detected: &str, text: &str, ms: u64, preview: bool) -> Option<String> {
        let lang = if text.chars().any(|c| matches!(c, 'ぁ'..='ゖ' | 'ァ'..='ヺ')) {
            "ja"
        } else if text.chars().any(|c| matches!(c, '가'..='힣')) {
            "ko"
        } else {
            detected
        };
        if !matches!(lang, "en" | "ja" | "zh" | "ko") {
            return Some(if self.current.is_empty() {
                "auto".into()
            } else {
                self.current.clone()
            });
        }
        if self.candidate != lang {
            self.candidate = lang.into();
            self.count = 0;
        }
        self.count = self.count.saturating_add(1);
        if self.current == lang {
            return Some(self.current.clone());
        }
        let distinct = matches!(lang, "ja" | "ko");
        let enough = if distinct {
            self.count >= 2 && ms >= 480
        } else {
            self.count >= 3 && ms >= 900
        };
        if enough
            || (!preview && (self.current.is_empty() || ms >= 1300 || (distinct && ms >= 600)))
        {
            self.current = lang.into();
        } else if !self.current.is_empty() {
            if preview {
                return None;
            }
            return Some(self.current.clone());
        }
        Some(lang.into())
    }
}

// Recognition keeps updating the current sentence while the translator is decoding.
// A new draft supersedes the pending draft. Completed sentences take priority.
fn stream(
    mut transcribe: impl FnMut(&[f32]) -> Result<(String, String), String>,
    mut translator: Option<Translator>,
    settings: &Settings,
    stop: &AtomicBool,
    on_line: &(impl Fn(&Line) + Sync),
) -> Result<Vec<Line>, String> {
    use std::{
        collections::VecDeque,
        sync::{Mutex, mpsc::sync_channel},
    };
    let pending = Mutex::new(VecDeque::<Line>::new());
    std::thread::scope(|scope| {
        let (wake, rx) = sync_channel(1);
        let worker = scope.spawn(|| {
            let mut history = Vec::new();
            let mut last: Option<Line> = None;
            for () in rx {
                while !stop.load(Ordering::Relaxed) {
                    let Some(mut line) = pending.lock().unwrap().pop_front() else {
                        break;
                    };
                    if let Some(cached) = last.as_ref().filter(|old| {
                        old.id == line.id
                            && old.source == line.source
                            && old.original == line.original
                    }) {
                        line.translation.clone_from(&cached.translation);
                    } else if let Err(error) =
                        translate_line(&mut translator, &mut line, settings, stop, on_line)
                    {
                        stop.store(true, Ordering::Relaxed);
                        return Err(error);
                    }
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    if !line.preview || !line.translation.is_empty() {
                        on_line(&line);
                    }
                    if line.preview {
                        last = Some(line);
                    } else {
                        last = None;
                        if let Some(mt) = &mut translator {
                            mt.remember(&line.source, &line.original, &line.translation);
                        }
                        if settings.save_history && !line.translation.is_empty() {
                            history.push(line);
                        }
                    }
                }
            }
            Ok(history)
        });
        let mut id = 1;
        let mut previous = String::new();
        let mut language = Language::default();
        let mut last_translation_ms = 0;
        let mut last_whisper_ms = 0;
        let captured = capture::run(stop, true, |audio, preview| {
            let ms = audio.len() as u64 / 16;
            // Whisper needs more speech than the short ONNX previews. Skip stale
            // partial windows, always pass the entire final phrase.
            if !matches!(settings.asr.as_str(), "sense" | "reazon") {
                if preview && ms < last_whisper_ms + 850 {
                    return Ok(());
                }
                last_whisper_ms = if preview { ms } else { 0 };
            }
            let (mut source, mut original) = if audio.is_empty() {
                (String::new(), String::new())
            } else {
                transcribe(&audio)?
            };
            if audio.is_empty() {
                language = Language::default();
            } else if settings.source != "auto" {
                source.clone_from(&settings.source);
            } else if original.chars().any(char::is_alphanumeric) {
                let Some(lang) = language.observe(&source, &original, ms, preview) else {
                    return Ok(());
                };
                source = lang;
            }
            // Normalize changing token boundaries before comparing Japanese drafts.
            if source == "ja" && !original.chars().any(|ch| ch.is_ascii_alphabetic()) {
                original.retain(|ch| ch != ' ');
            }
            if !original.chars().any(char::is_alphanumeric) {
                original.clear();
            }
            if preview && (original.is_empty() || previous == original) {
                return Ok(());
            }
            let mut line = Line {
                id,
                start: 0,
                end: audio.len() as u64 / 16,
                source,
                original,
                translation: String::new(),
                preview: true,
            };
            if !line.original.is_empty() && previous != line.original {
                if line.source == settings.target {
                    line.translation.clone_from(&line.original);
                }
                on_line(&line);
            }
            if preview {
                previous.clone_from(&line.original);
                if line.source == settings.target {
                    return Ok(());
                }
                // Render every source revision. Coalesce expensive translation restarts.
                if ms < 520 || (last_translation_ms != 0 && ms < last_translation_ms + 850) {
                    return Ok(());
                }
                last_translation_ms = ms;
            } else {
                previous.clear();
                last_translation_ms = 0;
                id += 1;
            }
            line.preview = preview;
            let mut jobs = pending.lock().unwrap();
            if jobs.back().is_some_and(|job| job.preview) {
                jobs.pop_back();
            }
            if jobs.len() == 2 {
                if preview {
                    return Ok(());
                }
                // Retire an expired draft in the UI even when translation cannot keep up.
                if let Some(skipped) = jobs.pop_front() {
                    on_line(&skipped);
                }
            }
            jobs.push_back(line);
            let _ = wake.try_send(());
            Ok(())
        });
        drop(wake);
        let lines = worker.join().map_err(|_| "翻译线程意外退出")??;
        captured?;
        Ok(lines)
    })
}
