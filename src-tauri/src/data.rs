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
    pub use_proxy: bool,
    pub format: String,
    pub bilingual: bool,
    pub save_history: bool,
    pub font_size: u8,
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
