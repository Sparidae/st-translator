use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
};

pub struct Translator {
    child: Child,
    output: BufReader<ChildStdout>,
    live: bool,
    zhiyi: bool,
}

impl Translator {
    pub fn new(
        runtime: &Path,
        model: &Path,
        live: bool,
        vulkan: bool,
        zhiyi: bool,
    ) -> Result<Self, String> {
        let dir = runtime.join("mt");
        let mut child = Command::new(dir.join("st-mt.exe"))
            .current_dir(dir)
            .arg(model)
            .args(live.then_some("--live"))
            .args(vulkan.then_some("--vulkan"))
            .args(zhiyi.then_some("--zhiyi"))
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("无法启动本地翻译引擎：{e}"))?;
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut engine = Self {
            child,
            output,
            live,
            zhiyi,
        };
        engine.read_reply(|_| {})?;
        Ok(engine)
    }

    pub fn translate(
        &mut self,
        text: &str,
        source: &str,
        target: &str,
        interim: impl FnMut(&str),
    ) -> Result<String, String> {
        if source == target {
            return Ok(text.to_owned());
        }
        let (zh, en) = match target {
            "zh" => ("简体中文", "Simplified Chinese"),
            "ja" => ("日语", "Japanese"),
            "ko" => ("韩语", "Korean"),
            "en" => ("英语", "English"),
            _ => return Err("不支持的翻译目标语言".into()),
        };
        let instruction = if self.zhiyi {
            let target_name = if target == "zh" { "Chinese" } else { en };
            format!(
                "Translate the input method candidate into {target_name}. Use the context only to pick the meaning. Output only the translation."
            )
        } else if source == "zh" || target == "zh" {
            format!("将以下文本翻译为{zh}，注意只需要输出翻译后的结果，不要额外解释：")
        } else {
            format!("Translate the following segment into {en}, without additional explanation.")
        };
        // Two lines per request. Only the model path is passed on the command line.
        let mut text = text.replace(['\r', '\n'], " ");
        if self.zhiyi {
            let language = match source {
                "ja" => "Japanese",
                "zh" => "Chinese",
                "ko" => "Korean",
                "en" => "English",
                _ => "Text",
            };
            text = format!("{language}: {text}");
        }
        writeln!(self.child.stdin.as_mut().unwrap(), "{instruction}\n{text}")
            .map_err(|e| format!("无法发送翻译请求：{e}"))?;
        self.read_reply(interim)
    }

    fn read_reply(&mut self, mut interim: impl FnMut(&str)) -> Result<String, String> {
        let mut bytes = Vec::new();
        loop {
            bytes.clear();
            self.output
                .read_until(b'\n', &mut bytes)
                .map_err(|e| format!("无法读取译文：{e}"))?;
            if bytes.first() != Some(&b'~') {
                break;
            }
            // The next cumulative preview repairs a token ending partway through a UTF-8 character.
            if let Ok(text) = std::str::from_utf8(&bytes[1..]) {
                if !text.trim().is_empty() {
                    interim(text.trim());
                }
            }
        }
        let reply = std::str::from_utf8(&bytes).map_err(|_| "译文编码无效")?;
        if let Some(error) = reply.strip_prefix('-') {
            return Err(error.trim().to_owned());
        }
        let value = reply
            .strip_prefix('+')
            .ok_or("本地翻译引擎异常退出，请检查应用安装及 VC++ 运行库")?
            .trim();
        if value.is_empty() && !self.live {
            return Err("翻译模型返回了空译文".into());
        }
        Ok(value.to_owned())
    }
}

impl Drop for Translator {
    fn drop(&mut self) {
        self.child.stdin.take();
        let _ = self.child.wait();
    }
}
