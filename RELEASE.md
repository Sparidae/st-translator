# Windows x64 发布与升级

普通本地构建不连接更新源。退出托盘应用后，运行新版安装包即可覆盖升级。第一次切换到带在线更新的版本，也要先手动安装一次。

正式版在用户点击“检查更新”时才访问 GitHub Releases。用户确认后，应用下载新版安装包，校验签名和签名中的版本号，校验通过才交给 NSIS 安装并重启。更新服务不接收音频、字幕和历史记录。

## 首次发布

对外分发前，请核对第三方许可，特别是随包分发的 FFmpeg 对应源码和构建材料、VC++ 运行库，以及下载模型适用的地域和用途限制。FFmpeg 版本和构建来源见安装目录中的 `runtime/ffmpeg/SOURCE.txt`。模型不进入应用安装包。

1. 使用用户无需登录即可下载发布附件的 GitHub 仓库。保护 `v*` 标签，只允许维护者创建。
2. 在项目根目录执行 `npm ci`，在仓库外生成一对[更新签名密钥](https://v2.tauri.app/plugin/updater/#signing-updates)。设置密码，将私钥和密码分别安全备份。后续版本须沿用这对密钥。

   ```powershell
   npm run tauri -- signer generate -w "$HOME\st-translator.key"
   ```

3. 在 GitHub 的 Settings → Secrets and variables → Actions 中填入文件内容，去掉首尾空白。

   | 类型 | 名称 | 值 |
   | --- | --- | --- |
   | Variable | `TAURI_UPDATER_PUBLIC_KEY` | `st-translator.key.pub` 内容 |
   | Secret | `TAURI_SIGNING_PRIVATE_KEY` | `st-translator.key` 内容 |
   | Secret | `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | 私钥密码 |

Tauri 更新签名用于验证应用内下载的安装包。Windows 首次安装显示的发布者由 Authenticode 代码签名决定，本工作流未配置该证书。

## 发布每一版

1. 在 `src-tauri/Cargo.toml` 的 `version` 设置更高的 `主版本.次版本.修订号`，执行 `cargo metadata --filter-platform x86_64-pc-windows-msvc --manifest-path src-tauri/Cargo.toml --format-version 1 | Out-Null` 同步锁文件。保持应用标识、产品名和安装范围不变。提交代码及两个依赖锁文件。
2. 在确认过的提交上创建同名版本标签，例如 `v0.1.0`，推送该标签。工作流会核对标签，准备本地运行库，使用锁定依赖构建并签名，只创建 GitHub Release 草稿。
3. 检查构建日志中没有密钥不匹配警告。在草稿中确认存在安装包、对应的 `.exe.sig` 和 `latest.json`，并核对清单中的版本与资产名称。下载草稿中的安装包，确认可从旧版覆盖安装，模型、设置和历史仍可用。
4. 补充更新说明，发布为最新正式版。保留附件名称，以便旧版通过 [latest 链接](https://docs.github.com/en/repositories/releasing-projects-on-github/linking-to-releases) 找到 `latest.json`。在旧版中点击检查更新，确认下载、校验、安装和重启后版本正确。

如需撤回有问题的版本，修复或还原对应代码后用更高的修订号重新发布。已经安装的客户端只会接受更高版本。丢失私钥时须通过手动安装带新公钥的版本重建更新通道。

## 本地版本记录

### 0.1.5

修复主窗口有时在应用状态注册前调用 `get_state` 而无法初始化的问题。主界面、Windows 程序和安装包采用新的波形与字幕图标，系统托盘使用为小尺寸单独绘制的版本。

### 0.1.4

新增可选 Whisper Tiny、Medium、Large V3 Turbo 和 Large V3 多语量化模型。默认仍按原配置使用，不自动下载。手动称谓表按目标语言在本机保存，本次翻译中自动参考最近定稿的双语上下文。实时预览保持先出原文，译文更新频率下调以减少整句重写。

### 0.1.3

实时字幕尽量保留已显示的句首，让修改集中在句尾，定稿时再整体校正。自动语种判断增加连续确认。实时识别、文件识别、文本翻译分别选择，新增 Zhiyi V5 0.5B 和可选 Vulkan 翻译。默认仍使用 HY-MT 和 CPU。

在一台 Ryzen 7 9800X3D、RTX 5070 Ti 的电脑上，用同一段约 22 秒的中英日韩音频以原速回放，目标为中文。以下是模型进程占整机 CPU 的平均比例，未计入主界面与模型加载阶段。显存为回放期间采样到的独立显存用量。

| 版本与翻译方式 | 识别 CPU | 翻译 CPU | 翻译独立显存 |
| --- | ---: | ---: | ---: |
| 0.1.2 HY-MT CPU | 7.8% | 23.3% | 无 GPU 推理 |
| 0.1.3 HY-MT CPU | 6.3% | 8.8% | 无 GPU 推理 |
| 0.1.3 HY-MT Vulkan | 5.5% | 3.7% | 约 1451 MiB |
| 0.1.3 Zhiyi CPU | 5.3% | 2.7% | 无 GPU 推理 |
| 0.1.3 Zhiyi Vulkan | 5.4% | 1.8% | 约 706 MiB |

六段语音的定稿语种均正确。小模型在一条韩语样例中把词语误解为人名。首次使用 Vulkan 有初始化开销，短样例数据不代表长时间运行或其他硬件的表现。

### 0.1.2

首个 GitHub Releases 正式版。后续版本继续提供固定附件名 `ST-Translator-x64-setup.exe`、签名、SHA-256 和 `latest.json`。同时发布与打包版 FFmpeg 对应的源码、构建脚本和配置。

实时默认使用 SenseVoiceSmall INT8。原文与译文按句滚动修正，定稿才进入历史，修复了首次检测为英文后无法切换其他语言的问题。模型下载增加代理开关和文件连通性检查。

### 0.1.1

实时字幕对接近静音的停顿等待 260 毫秒，微弱声音仍按 440 毫秒判断。连续说话仍有 5 秒切分上限。

在 Ryzen 7 9800X3D 上用 CPU 回放 3 句英文合成语音，连续重复 5 次。每 20 毫秒送入一帧 16 kHz 单声道音频，自动识别语言，Whisper Base Q5 转写，HY-MT1.5 1.8B Q4 翻译成中文。两版均得到 15 条相同译文。从每段最后一个超过音量阈值的帧到译文就绪，中位数从 720 降至 552 毫秒，首句从 1181 降至 1011 毫秒。计时包含等待停顿，排除模型加载、声卡采集与窗口绘制。尚未覆盖长时间播放、带背景声的低语和其他语言。

### 0.1.0

首个 Windows x64 本地安装包，含语音识别、四语翻译、外挂字幕、实时回环、托盘、可选历史和模型管理。在线更新仅在配置签名密钥与发布源的构建中启用。
