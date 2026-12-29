use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::Emitter;

const WHISPER: &str = "ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1";

struct Weight {
    id: &'static str,
    name: &'static str,
    kind: &'static str,
    repo: &'static str,
    file: &'static str,
    bytes: u64,
    sha256: &'static str,
}

const WEIGHTS: &[Weight] = &[
    Weight {
        id: "sense",
        name: "SenseVoiceSmall INT8",
        kind: "live",
        repo: "csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/resolve/2365baeacb507f821a0c8120fcee3d484dba7a07",
        file: "model.int8.onnx",
        bytes: 239_233_841,
        sha256: "c71f0ce00bec95b07744e116345e33d8cbbe08cef896382cf907bf4b51a2cd51",
    },
    Weight {
        id: "tiny",
        name: "Whisper Tiny · Q5",
        kind: "asr",
        repo: WHISPER,
        file: "ggml-tiny-q5_1.bin",
        bytes: 32_152_673,
        sha256: "818710568da3ca15689e31a743197b520007872ff9576237bda97bd1b469c3d7",
    },
    Weight {
        id: "base",
        name: "Whisper Base · Q5",
        kind: "asr",
        repo: WHISPER,
        file: "ggml-base-q5_1.bin",
        bytes: 59_707_625,
        sha256: "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898",
    },
    Weight {
        id: "small",
        name: "Whisper Small · Q5",
        kind: "asr",
        repo: WHISPER,
        file: "ggml-small-q5_1.bin",
        bytes: 190_085_487,
        sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
    },
    Weight {
        id: "medium",
        name: "Whisper Medium · Q5",
        kind: "asr",
        repo: WHISPER,
        file: "ggml-medium-q5_0.bin",
        bytes: 539_212_467,
        sha256: "19fea4b380c3a618ec4723c3eef2eb785ffba0d0538cf43f8f235e7b3b34220f",
    },
    Weight {
        id: "turbo",
        name: "Whisper Large V3 Turbo · Q5",
        kind: "asr",
        repo: WHISPER,
        file: "ggml-large-v3-turbo-q5_0.bin",
        bytes: 574_041_195,
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
    },
    Weight {
        id: "large",
        name: "Whisper Large V3 · Q5",
        kind: "asr",
        repo: WHISPER,
        file: "ggml-large-v3-q5_0.bin",
        bytes: 1_081_140_203,
        sha256: "d75795ecff3f83b5faa89d1900604ad8c780abd5739fae406de19f23ecd98ad1",
    },
    Weight {
        id: "zhiyi",
        name: "Zhiyi V5 0.5B · Q4",
        kind: "mt",
        repo: "zhiyi-ime/zhiyi-ime-translator-0.5B/resolve/505f1b3a329e384b9280c4218b048f43645e7f80",
        file: "zhiyi-mt-v5-1226-Q4_K_M.gguf",
        bytes: 321_517_856,
        sha256: "33aa67c7abf3b9edf1e61383921c9e39bc7b1653de999ce1a47beda275c9e309",
    },
    Weight {
        id: "hy",
        name: "HY-MT1.5 1.8B · Q4",
        kind: "mt",
        repo: "tencent/HY-MT1.5-1.8B-GGUF/resolve/265b2e615a7dc9b06c435dc878829ad99a512ba2",
        file: "HY-MT1.5-1.8B-Q4_K_M.gguf",
        bytes: 1_133_080_512,
        sha256: "4383ac0c3c8e476de98ff979c2a3f069f8c4fb385e7860cf2d28da896cc477c7",
    },
];

#[derive(Serialize)]
pub struct Model {
    id: &'static str,
    name: &'static str,
    kind: &'static str,
    size: String,
    ready: bool,
    threads: usize,
    ram: &'static str,
    vram: &'static str,
}

fn weight(id: &str) -> Result<&'static Weight, String> {
    WEIGHTS
        .iter()
        .find(|w| w.id == id)
        .ok_or_else(|| "未知模型".into())
}

pub fn path(dir: &Path, id: &str) -> Result<PathBuf, String> {
    let w = weight(id)?;
    let file = dir.join(w.file);
    if fs::metadata(&file).is_ok_and(|m| m.len() == w.bytes) {
        Ok(file)
    } else {
        Err(format!("请先在设置中下载 {}", w.name))
    }
}

pub fn supports_asr(id: &str, live: bool) -> bool {
    WEIGHTS
        .iter()
        .any(|w| w.id == id && (w.kind == "asr" || (live && w.kind == "live")))
}

pub fn cpu_threads() -> usize {
    std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).clamp(1, 4))
}

pub fn list(dir: &Path) -> Vec<Model> {
    WEIGHTS
        .iter()
        .map(|w| Model {
            id: w.id,
            name: w.name,
            kind: w.kind,
            size: if w.bytes >= 1_000_000_000 {
                format!("{:.2} GB", w.bytes as f64 / 1e9)
            } else {
                format!("{:.0} MB", w.bytes as f64 / 1e6)
            },
            ready: path(dir, w.id).is_ok(),
            threads: cpu_threads(),
            ram: match w.id {
                "sense" => "约 340 MB",
                "tiny" => "约 300 MB",
                "base" => "约 350 MB",
                "medium" | "turbo" => "约 2 GB",
                "large" => "约 3 GB",
                "small" => "约 800 MB",
                "zhiyi" => "约 640 MB",
                _ => "约 2.0 GB",
            },
            vram: match w.id {
                "hy" => "约 1.5 GB",
                "zhiyi" => "约 740 MB",
                _ => "",
            },
        })
        .collect()
}

#[derive(Clone, Serialize)]
struct Progress {
    id: &'static str,
    progress: u64,
}

fn proxy_address() -> Option<String> {
    for key in ["HTTPS_PROXY", "ALL_PROXY"] {
        if let Ok(address) = std::env::var(key) {
            if !address.is_empty() {
                return Some(address);
            }
        }
    }
    let internet = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        .ok()?;
    let server: String = internet.get_value("ProxyServer").ok()?;
    let address = if server.contains('=') {
        server
            .split(';')
            .find_map(|item| item.trim().strip_prefix("https="))?
    } else {
        server.trim()
    };
    // A local proxy client may leave its loopback listener configured while the OS switch is off.
    if internet.get_value::<u32, _>("ProxyEnable").ok() != Some(1)
        && !matches!(
            address.rsplit_once(':')?.0,
            "127.0.0.1" | "localhost" | "[::1]"
        )
    {
        return None;
    }
    Some(if address.contains("://") {
        address.to_owned()
    } else {
        format!("http://{address}")
    })
}

fn client(use_proxy: bool) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .no_proxy()
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(40));
    if use_proxy {
        let address =
            proxy_address().ok_or("没有可用代理，请配置 Windows 手动代理或 HTTPS_PROXY")?;
        builder = builder.proxy(reqwest::Proxy::all(address).map_err(|_| "代理地址无效")?);
    }
    builder.build().map_err(|_| "无法初始化下载连接".to_owned())
}

fn url(w: &Weight) -> String {
    format!("https://huggingface.co/{}/{}", w.repo, w.file)
}

pub async fn test_connection(use_proxy: bool) -> Result<String, String> {
    let client = client(use_proxy)?;
    let route = if use_proxy { "代理" } else { "直连" };
    for w in WEIGHTS {
        let mut response = client
            .get(url(w))
            .header(reqwest::header::RANGE, "bytes=0-3")
            .timeout(Duration::from_secs(12))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| format!("{} {route}失败：{}", w.name, e.without_url()))?;
        let expected = match w.kind {
            "live" => b"\x08\x07\x12\x0d",
            "mt" => b"GGUF",
            _ => b"lmgg",
        };
        let mut head = Vec::<u8>::with_capacity(4);
        while head.len() < 4 {
            let Some(bytes) = response
                .chunk()
                .await
                .map_err(|_| format!("{} 读取超时", w.name))?
            else {
                break;
            };
            head.extend(bytes.iter().take(4 - head.len()));
        }
        if head.as_slice() != expected {
            return Err(format!("{} 未返回有效的模型数据", w.name));
        }
    }
    Ok(format!("{route}正常，所有模型均可访问"))
}

pub async fn download(
    app: tauri::AppHandle,
    dir: PathBuf,
    id: String,
    use_proxy: bool,
) -> Result<(), String> {
    let w = weight(&id)?;
    let mut response = client(use_proxy)?
        .get(url(w))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| {
            format!(
                "无法下载模型，请确认可访问 Hugging Face。{}",
                e.without_url()
            )
        })?;
    let temp = dir.join(format!("{}.part", w.file));
    let notify = |progress| {
        let _ = app.emit("download-progress", Progress { id: w.id, progress });
    };
    let result = async {
        let disk_error = |e| format!("无法写入模型文件。{e}");
        let mut file = BufWriter::new(File::create(&temp).map_err(disk_error)?);
        let mut hash = Sha256::new();
        let mut bytes = 0;
        let mut progress = 0;
        notify(0);
        while let Some(data) = response.chunk().await.map_err(|_| "下载中断，请重试")? {
            bytes += data.len() as u64;
            if bytes > w.bytes {
                return Err("模型文件大小异常，请重试".to_owned());
            }
            file.write_all(&data).map_err(disk_error)?;
            hash.update(&data);
            let next = bytes * 100 / w.bytes;
            if next > progress && next < 100 {
                progress = next;
                notify(progress);
            }
        }
        if bytes != w.bytes || format!("{:x}", hash.finalize()) != w.sha256 {
            return Err("模型文件校验失败，请重新下载".to_owned());
        }
        file.flush().map_err(disk_error)?;
        drop(file);
        fs::rename(&temp, dir.join(w.file)).map_err(disk_error)?;
        notify(100);
        Ok(())
    }
    .await;
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
