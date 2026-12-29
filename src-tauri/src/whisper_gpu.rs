use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
};

pub struct WhisperGpu {
    child: Child,
    output: BufReader<ChildStdout>,
}

impl WhisperGpu {
    pub fn new(runtime: &Path, model: &Path, source: &str, live: bool) -> Result<Self, String> {
        let dir = runtime.join("whisper");
        let mut child = Command::new(dir.join("st-whisper-gpu.exe"))
            .current_dir(dir)
            .arg(model)
            .arg(source)
            .args(live.then_some("--live"))
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("无法启动 Whisper Vulkan，请检查显卡驱动和应用安装：{e}"))?;
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut engine = Self { child, output };
        if engine.read_line()?.trim_end() != "+ready" {
            return Err("Whisper Vulkan 初始化失败".into());
        }
        Ok(engine)
    }

    pub fn transcribe(&mut self, audio: &[f32]) -> Result<Vec<(u64, u64, String, String)>, String> {
        let samples = audio.len().max(16_000);
        let mut frame = Vec::with_capacity(4 + samples * 4);
        frame.extend_from_slice(&(samples as u32).to_le_bytes());
        for sample in audio {
            frame.extend_from_slice(&sample.to_le_bytes());
        }
        frame.resize(4 + samples * 4, 0);
        self.child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(&frame)
            .map_err(|e| format!("无法向 Whisper Vulkan 发送音频：{e}"))?;

        let mut segments = Vec::new();
        loop {
            let line = self.read_line()?;
            if line.trim_end() == "." {
                return Ok(segments);
            }
            let invalid = "Whisper Vulkan 返回格式异常";
            let mut fields = line.strip_prefix('+').ok_or(invalid)?.splitn(4, '\t');
            let start = fields.next().ok_or(invalid)?.parse().map_err(|_| invalid)?;
            let end = fields.next().ok_or(invalid)?.parse().map_err(|_| invalid)?;
            let lang = fields.next().ok_or(invalid)?;
            let text = fields.next().ok_or(invalid)?.trim();
            if !text.is_empty() {
                segments.push((start, end, lang.to_owned(), text.to_owned()));
            }
        }
    }

    fn read_line(&mut self) -> Result<String, String> {
        let mut reply = String::new();
        self.output
            .read_line(&mut reply)
            .map_err(|e| format!("无法读取听写结果：{e}"))?;
        if reply.is_empty() {
            return Err("Whisper Vulkan 进程已退出，请检查驱动、显存或切换到 CPU".into());
        }
        if let Some(error) = reply.strip_prefix('-') {
            return Err(error.trim().to_owned());
        }
        Ok(reply)
    }
}

impl Drop for WhisperGpu {
    fn drop(&mut self) {
        self.child.stdin.take();
        let _ = self.child.wait();
    }
}
