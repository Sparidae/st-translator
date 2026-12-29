use crate::engine::Line;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub source: String,
    pub target: String,
    pub asr: String,
    pub live_asr: String,
    pub mt: String,
    pub device: String,
    pub glossary: std::collections::BTreeMap<String, String>,
    pub use_proxy: bool,
    pub format: String,
    pub bilingual: bool,
    pub save_history: bool,
    pub font_size: u8,
}

impl Settings {
    pub fn terms(&self, target: &str) -> Result<Vec<(&str, &str)>, String> {
        let mut pairs = Vec::new();
        if let Some(list) = self.glossary.get(target) {
            for (index, raw) in list.lines().enumerate() {
                let raw = raw.trim();
                if raw.is_empty() {
                    continue;
                }
                let (source, translation) = raw.split_once(['=', '＝']).unwrap_or((raw, ""));
                let pair = (source.trim(), translation.trim());
                if pair.0.is_empty()
                    || pair.1.is_empty()
                    || raw.chars().count() > 96
                    || raw.chars().any(char::is_control)
                {
                    return Err(format!(
                        "{target} 第 {} 行请填写「原文=译名」，每行不超过 96 个字符",
                        index + 1
                    ));
                }
                if pairs.iter().any(|(s, _)| *s == pair.0) {
                    return Err(format!("{target} 第 {} 行的原文重复", index + 1));
                }
                pairs.push(pair);
            }
            pairs.sort_by_key(|(term, _)| std::cmp::Reverse(term.len()));
        }
        Ok(pairs)
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            source: "auto".into(),
            target: "zh".into(),
            asr: "base".into(),
            live_asr: "sense".into(),
            mt: "hy".into(),
            device: "cpu".into(),
            glossary: Default::default(),
            use_proxy: false,
            format: "srt".into(),
            bilingual: true,
            save_history: false,
            font_size: 29,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Record {
    pub time: u64,
    pub title: String,
    pub source: String,
    pub target: String,
    pub output: Option<PathBuf>,
    pub lines: Vec<Line>,
}

#[derive(Default, Deserialize, Serialize)]
pub struct Library {
    pub settings: Settings,
    pub history: Vec<Record>,
}

impl Library {
    pub fn load(dir: &Path) -> std::io::Result<Self> {
        match fs::read(dir.join("library.json")) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let temp = dir.join("library.tmp");
        let json = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        fs::write(&temp, json)
            .and_then(|_| fs::rename(&temp, dir.join("library.json")))
            .map_err(|e| format!("无法保存本地记录：{e}"))
    }
}
