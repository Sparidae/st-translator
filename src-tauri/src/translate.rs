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
    glossary: Vec<(String, String)>,
    language: String,
    recent: std::collections::VecDeque<(String, String)>,
}

impl Translator {
    pub fn new(
        runtime: &Path,
        model: &Path,
        live: bool,
        vulkan: bool,
        zhiyi: bool,
        terms: Vec<(&str, &str)>,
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
            glossary: terms
                .into_iter()
                .map(|(a, b)| (a.to_owned(), b.to_owned()))
                .collect(),
            language: String::new(),
            recent: Default::default(),
        };
        engine.read_reply(|_| {})?;
        Ok(engine)
    }

    // Only finalized pairs are context. No drafts or automatic names are stored on disk.
    pub fn remember(&mut self, source: &str, text: &str, translation: &str) {
        if self.language != source {
            self.recent.clear();
            self.language = source.into();
        }
        if !translation.is_empty() && !text.is_empty() {
            self.recent.push_front((
                text.replace(['\r', '\n', '\x1e'], " "),
                translation.replace(['\r', '\n', '\x1e'], " "),
            ));
            self.recent.truncate(32);
        }
    }

    fn context(&self, source: &str, text: &str) -> Option<&(String, String)> {
        if self.language != source {
            return None;
        }
        // Use the actual earlier bilingual example rather than guessing a name's translation.
        let titles: &[&str] = match source {
            "ja" => &[
                "お兄ちゃん",
                "お姉ちゃん",
                "兄さん",
                "姉さん",
                "先輩",
                "先生",
                "部長",
                "お父さん",
                "お母さん",
                "ご主人様",
            ],
            "ko" => &[
                "오빠",
                "언니",
                "누나",
                "형님",
                "선생님",
                "선배",
                "사장님",
                "아버지",
                "어머니",
            ],
            "zh" => &[
                "哥哥", "姐姐", "学长", "学姐", "老师", "前辈", "师父", "爸爸", "妈妈", "主人",
            ],
            "en" => &[
                "brother",
                "sister",
                "Professor",
                "Doctor",
                "Mr.",
                "Miss",
                "Mrs.",
                "Ms.",
            ],
            _ => &[],
        };
        self.recent
            .iter()
            .find(|(old, _)| {
                titles.iter().any(|t| text.contains(t) && old.contains(t))
                    || [
                        "さん",
                        "ちゃん",
                        "くん",
                        "様",
                        "老师",
                        "先生",
                        "小姐",
                        "님",
                        "씨",
                    ]
                    .iter()
                    .any(|suffix| {
                        let Some((before, _)) = text.split_once(suffix) else {
                            return false;
                        };
                        let prefix = before.trim_end();
                        let Some(last) = prefix.chars().next_back().filter(|c| c.is_alphanumeric())
                        else {
                            return false;
                        };
                        old.contains(&format!("{last}{suffix}"))
                    })
            })
            .or_else(|| self.recent.front())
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
        let mut pairs = Vec::new();
        for (term, name) in &self.glossary {
            if !text.contains(term)
                || pairs
                    .iter()
                    .any(|(known, _): &(&str, &str)| known.contains(term.as_str()))
            {
                continue;
            }
            if text.trim_matches(|c: char| c.is_whitespace() || "。！？!?，,、.".contains(c))
                == term
            {
                return Ok(text.replacen(term, name, 1));
            }
            pairs.push((term.as_str(), name.as_str()));
            if pairs.len() == 3 {
                break;
            }
        }
        let previous = self.context(source, text);
        let instruction = if self.zhiyi {
            let target_name = if target == "zh" { "Chinese" } else { en };
            format!(
                "Translate the input method candidate into {target_name}. Use the context only to pick the meaning. Output only the translation."
            )
        } else if !pairs.is_empty() {
            let hints = pairs
                .iter()
                .map(|(term, name)| format!("{term} 翻译成 {name}"))
                .collect::<Vec<_>>()
                .join("\x1e");
            format!(
                "参考下面的翻译：\x1e{hints}\x1e\x1e将以下文本翻译为{zh}，注意只需要输出翻译后的结果，不要额外解释："
            )
        } else if let Some((original, translated)) =
            previous.filter(|_| text.chars().count() <= 140)
        {
            let context: String = format!("{original} → {translated}")
                .chars()
                .take(120)
                .collect();
            format!(
                "{context}\x1e参考上面的信息，把下面的文本翻译成{zh}，注意不需要翻译上文，也不要额外解释："
            )
        } else if source == "zh" || target == "zh" {
            format!("将以下文本翻译为{zh}，注意只需要输出翻译后的结果，不要额外解释：")
        } else {
            format!("Translate the following segment into {en}, without additional explanation.")
        };
        // Two lines per request. Only the model path is passed on the command line.
        let mut text = text.replace(['\r', '\n', '\x1e'], " ");
        if self.zhiyi {
            let language = match source {
                "ja" => "Japanese",
                "zh" => "Chinese",
                "ko" => "Korean",
                "en" => "English",
                _ => "Text",
            };
            let hint = if pairs.is_empty() {
                previous
                    .map(|(a, b)| format!("{a} → {b}"))
                    .unwrap_or_default()
            } else {
                pairs
                    .iter()
                    .map(|(a, b)| format!("{a} → {b}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            text = format!("{language}: {text}");
            if !hint.is_empty() {
                text = format!(
                    "Context: {}\x1e{text}",
                    hint.chars().take(80).collect::<String>()
                );
            }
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
