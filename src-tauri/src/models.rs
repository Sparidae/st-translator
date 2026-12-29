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

type ModelFile = (&'static str, u64, &'static str);

const REAZON_PARTS: &[ModelFile] = &[
    (
        "decoder-epoch-99-avg-1.onnx",
        11767836,
        "58b18211ae06265466bfa17172dab574df94f76c8bcb61a3640c28ba860e4124",
    ),
    (
        "joiner-epoch-99-avg-1.onnx",
        10720115,
        "d38a81d1191c9ed6de6a1719503692e07e3e973e2364adde0abae5eaaded1174",
    ),
    (
        "tokens.txt",
        45754,
        "2c3ac659818a48a0c04010e0593bbc4d7c8a24a054340b01131499c05fd52def",
    ),
];

impl Weight {
    fn parts(&self) -> impl Iterator<Item = ModelFile> {
        let extra = if self.id == "reazon" {
            REAZON_PARTS
        } else {
            &[]
        };
        std::iter::once((self.file, self.bytes, self.sha256)).chain(extra.iter().copied())
    }

    fn size(&self) -> u64 {
        self.parts().map(|(_, bytes, _)| bytes).sum()
    }

    fn directory(&self, root: &Path) -> PathBuf {
        if self.id == "reazon" {
            root.join("reazon")
        } else {
            root.to_owned()
        }
    }
}

const WEIGHTS: &[Weight] = &[
    Weight {
        id: "sense",
        name: "SenseVoiceSmall INT8",
        kind: "asr",
        repo: "csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/resolve/2365baeacb507f821a0c8120fcee3d484dba7a07",
        file: "model.int8.onnx",
        bytes: 239_233_841,
        sha256: "c71f0ce00bec95b07744e116345e33d8cbbe08cef896382cf907bf4b51a2cd51",
    },
    Weight {
        id: "reazon",
        name: "ReazonSpeech K2 V2",
        kind: "asr",
        repo: "reazon-research/reazonspeech-k2-v2/resolve/291488c8151be24d7da4bf7af26e533fad96e407",
        file: "encoder-epoch-99-avg-1.onnx",
        bytes: 592347848,
        sha256: "ecdb0b771e16104aaf8e579cb3c1e32fbd589eb641c5946d82b615bd366c5f96",
    },
    Weight {
        id: "kotoba",
        name: "Kotoba Whisper V2 · Q5",
        kind: "asr",
        repo: "kotoba-tech/kotoba-whisper-v2.0-ggml/resolve/e3a0cf6a62b95911703cfb97d819292e058f12c3",
        file: "ggml-kotoba-whisper-v2.0-q5_0.bin",
        bytes: 537819875,
        sha256: "4a3b92192b5d3578ff854a5876213e2e27af0c2d357492c2d14271e82c303658",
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
    let dir = w.directory(dir);
    if w.parts()
        .all(|(file, bytes, _)| fs::metadata(dir.join(file)).is_ok_and(|m| m.len() == bytes))
    {
        Ok(dir.join(w.file))
    } else {
        Err(format!("请先在设置中下载 {}", w.name))
    }
}

pub fn supports_asr(id: &str) -> bool {
    WEIGHTS.iter().any(|w| w.id == id && w.kind == "asr")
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
            size: if w.size() >= 1_000_000_000 {
                format!("{:.2} GB", w.size() as f64 / 1e9)
            } else {
                format!("{:.0} MB", w.size() as f64 / 1e6)
            },
            ready: path(dir, w.id).is_ok(),
            threads: cpu_threads(),
            ram: match w.id {
                "sense" => "约 340 MB",
                "kotoba" => "约 2 GB",
                "reazon" => "约 1.4 GB",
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
                "sense" => "约 600 MB",
                "reazon" => "约 1 GB",
                "tiny" | "base" => "约 500 MB",
                "small" | "kotoba" => "约 1 GB",
                "medium" | "turbo" => "约 1.5 GB",
                _ => "约 2.5 GB",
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

fn url(w: &Weight, file: &str) -> String {
    format!("https://huggingface.co/{}/{file}", w.repo)
}

pub async fn test_connection(use_proxy: bool) -> Result<String, String> {
    let client = client(use_proxy)?;
    let route = if use_proxy { "代理" } else { "直连" };
    for w in WEIGHTS {
        for (file, _, _) in w.parts() {
            let mut response = client
                .get(url(w, file))
                .header(reqwest::header::RANGE, "bytes=0-3")
                .timeout(Duration::from_secs(12))
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)
                .map_err(|e| format!("{} {route}失败：{}", w.name, e.without_url()))?;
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
            let valid = match w.id {
                "reazon" if file == "tokens.txt" => head.len() == 4,
                "reazon" => head == b"\x08\x07\x12\x07",
                "sense" => head == b"\x08\x07\x12\x0d",
                _ if w.kind == "mt" => head == b"GGUF",
                _ => head == b"lmgg",
            };
            if !valid {
                return Err(format!("{} 未返回有效的模型数据", w.name));
            }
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
    let dir = w.directory(&dir);
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建模型目录：{e}"))?;
    let client = client(use_proxy)?;
    let total = w.size();
    let notify = |progress| {
        let _ = app.emit("download-progress", Progress { id: w.id, progress });
    };
    notify(0);
    let mut done = 0;
    let mut progress = 0;
    for (file, size, checksum) in w.parts() {
        let dest = dir.join(file);
        if fs::metadata(&dest).is_ok_and(|m| m.len() == size) {
            done += size;
            continue;
        }
        let mut response = client
            .get(url(w, file))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| format!("无法下载 {file}：{}", e.without_url()))?;
        let temp = dir.join(format!("{file}.part"));
        let result: Result<(), String> = async {
            let disk_error = |e| format!("无法写入模型文件。{e}");
            let mut writer = BufWriter::new(File::create(&temp).map_err(disk_error)?);
            let mut hash = Sha256::new();
            let mut bytes = 0;
            while let Some(data) = response.chunk().await.map_err(|_| "下载中断，请重试")? {
                bytes += data.len() as u64;
                if bytes > size {
                    return Err(format!("{file} 大小异常，请重试"));
                }
                writer.write_all(&data).map_err(disk_error)?;
                hash.update(&data);
                let next = (done + bytes) * 100 / total;
                if next > progress && next < 100 {
                    progress = next;
                    notify(progress);
                }
            }
            if bytes != size || format!("{:x}", hash.finalize()) != checksum {
                return Err(format!("{file} 校验失败，请重新下载"));
            }
            writer.flush().map_err(disk_error)?;
            drop(writer);
            fs::rename(&temp, &dest).map_err(disk_error)
        }
        .await;
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result?;
        done += size;
    }
    notify(100);
    Ok(())
}
