use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
};

pub struct Sense {
    child: Child,
    output: BufReader<ChildStdout>,
}

impl Sense {
    pub fn new(runtime: &Path, model: &Path, source: &str) -> Result<Self, String> {
        let dir = runtime.join("sense");
        let mut child = Command::new(dir.join("st-sense.exe"))
            .current_dir(dir)
            .arg(model)
            .arg(source)
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("无法启动 SenseVoiceSmall：{e}"))?;
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut engine = Self { child, output };
        engine.read_reply()?;
        Ok(engine)
    }

    pub fn transcribe(&mut self, audio: &[f32]) -> Result<(String, String), String> {
        // A frame is the sample count followed by mono 16 kHz little-endian f32.
        let mut frame = Vec::with_capacity(4 + audio.len() * 4);
        frame.extend_from_slice(&(audio.len() as u32).to_le_bytes());
        for sample in audio {
            frame.extend_from_slice(&sample.to_le_bytes());
        }
        self.child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(&frame)
            .map_err(|e| format!("无法向 SenseVoiceSmall 发送音频：{e}"))?;
        let reply = self.read_reply()?;
        let (lang, text) = reply
            .split_once('\t')
            .ok_or("SenseVoiceSmall 返回格式异常")?;
        Ok((lang.to_owned(), text.trim().to_owned()))
    }

    fn read_reply(&mut self) -> Result<String, String> {
        let mut reply = String::new();
        self.output
            .read_line(&mut reply)
            .map_err(|e| format!("无法读取 SenseVoiceSmall 识别结果：{e}"))?;
        if let Some(error) = reply.strip_prefix('-') {
            return Err(error.trim().to_owned());
        }
        reply
            .strip_prefix('+')
            .map(str::to_owned)
            .ok_or_else(|| "SenseVoiceSmall 意外退出，请检查运行库和模型".to_owned())
    }
}

impl Drop for Sense {
    fn drop(&mut self) {
        self.child.stdin.take();
        let _ = self.child.wait();
    }
}
