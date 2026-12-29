# 听译 · ST Translator

中、英、日、韩本地实时字幕和文件翻译。适用于支持 AVX2 的 Windows x64 电脑。语音、文本和媒体均在本机处理，模型准备好后可断网使用。

[下载 Windows x64 安装包](https://github.com/Sparidae/st-translator/releases/latest/download/ST-Translator-x64-setup.exe) · [发布说明和 SHA-256](https://github.com/Sparidae/st-translator/releases/latest)

正式版启动后自动检查更新，持续运行时每 24 小时再查一次。发现新版本后，「设置」入口显示「有更新」，右键托盘也能看到版本号。可随时手动检查。确认后才下载安装包、验证签名并安装。升级保留已下载的模型、设置和历史。早期本地版 0.1.0 和 0.1.1 用户需退出托盘后手动安装一次正式版。

## 使用

1. 在「设置」下载需要的语音模型和翻译模型。实时字幕推荐 [SenseVoiceSmall INT8](https://huggingface.co/csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17)（239 MB），文件识别可选多语版 [Whisper](https://huggingface.co/ggerganov/whisper.cpp) 的 Tiny、Base、Small、Medium、Large V3 Turbo 或 Large V3。这些模型均可用于实时和文件听写。日语还可选 [ReazonSpeech K2 v2](https://huggingface.co/reazon-research/reazonspeech-k2-v2)（约 615 MB）和 [Kotoba-Whisper v2.0 Q5](https://huggingface.co/kotoba-tech/kotoba-whisper-v2.0-ggml)（约 538 MB）。日语专用模型自动将当前模式的源语言固定为日语，切回多语模型即恢复原来的选择。文本翻译可选 [HY-MT1.5 Q4](https://huggingface.co/tencent/HY-MT1.5-1.8B-GGUF)（约 1.13 GB）或 [Zhiyi V5 0.5B Q4](https://huggingface.co/zhiyi-ime/zhiyi-ime-translator-0.5B)（约 322 MB）。手动指定相同的源语言和目标语言可仅转写。
2. 在「实时字幕」选择源语言和目标语言后打开开关，捕获默认播放设备的混音。SenseVoiceSmall 会沿用已确认的语种，出现持续的新语种证据时再切换。预览优先修正句尾，停顿后校正整句。短句开头可能暂时识别错误，若只听日语可将源语言固定为日语。默认播放设备变化时应用会尝试重连。
3. 将音视频拖入「文件翻译」。SRT 或 LRC 写在源文件旁，重名时自动编号。视频使用第一条音轨，生成外挂字幕，不改变原媒体。勾选双语后同时导出原文和译文。
4. 悬浮字幕显示在主窗口所在屏幕下方，鼠标可穿透。关闭主窗口会隐藏到托盘。右键托盘可停止实时翻译或退出应用。

### 日语听写

- 只需要日文字幕时，选择日语专用模型，目标语言也选日语。无需加载文本翻译模型。
- 实时出字优先试 ReazonSpeech K2 或 SenseVoiceSmall 的 CPU 模式。GPU 模式下，Whisper 和 Kotoba 约每秒尝试刷新一次草稿，CPU 模式按停顿出字。转写速度和等到第一行字幕的时间不同。
- 有独立显卡时，文件听写优先试 Kotoba + GPU。Reazon 和 SenseVoice 依据原音频停顿切句并保留原时间轴，时间戳是句段边界。Whisper 和 Kotoba 使用模型给出的时码。

### 如果加载失败

翻译数据暂时不可用时，仍可切换页面、检查更新，或点击「重新加载」。配置或历史损坏时会以临时设置启动，本次更改不写入原文件。修复文件后重启应用即可重新读取。若旧版没有托盘更新入口且设置打不开，请先从托盘退出，再下载最新版覆盖安装。

### 称谓与上下文

打开「设置 → 称谓与译名」，选择目标语言，每行写一组，例如 `お兄ちゃん=哥哥`。点击「保存译名」，下次翻译时生效。删掉相应行并保存就能移除。手动词表保存在本机设置里，与是否保存历史无关。

同一个文件或实时会话里，翻译器最多保留最近 32 条同语种定稿。再次出现称谓时优先参考包含它的原译文，其他情况下参考相邻的定稿。切换源语言或结束任务后清除这段临时记忆。手动词表优先于自动参考，模型仍可能在整句里省略或误译称呼。为了减少反复改写，实时原文先出现，译文等到有一些上下文再更新。

### 设备与负载

「设置」里分组展示实时识别、文件识别和文本翻译模型，点击一行即可选择。低延迟实时字幕优先 SenseVoiceSmall，文件转写可先用 Whisper Small，侧重精度可试 Large V3，短句速度优先 Zhiyi，翻译质量优先 HY-MT。实时识别、文件识别和文本翻译都有独立的 CPU/GPU 选择，默认使用 CPU。Whisper、Kotoba 和文本翻译使用 Vulkan。SenseVoice 和 Reazon 使用 DirectML，部分算子仍由 CPU 执行。需要支持对应接口的显卡和驱动，首次使用会有额外初始化开销。如果 GPU 不兼容，请选回 CPU。列表中的耗时和内存是参考值。各阶段单独计时，实际体验会随硬件和语言变化。[听写测速](RELEASE.md#018) · [资源测量](RELEASE.md#013)

### 模型下载与代理

「测试连通性」请求模型清单中各文件的文件头，跟随 Hugging Face 下载重定向并核对文件类型。开启「使用代理」只改变应用内模型测试和下载的连接方式，按顺序读取 `HTTPS_PROXY`、`ALL_PROXY` 和 Windows 手动代理。关闭 Windows 代理时也可以明确选择使用已保存的本机回环代理。支持 HTTP/HTTPS 代理，不修改系统代理。若使用 PAC 自动配置，请改用手动代理地址或上述环境变量。也可把[清单](src-tauri/src/models.rs)里的模型原名文件放进「模型目录」。ReazonSpeech 的 encoder、decoder、joiner 三个 ONNX 文件和 tokens.txt 必须一起放在该目录下的 `reazon` 文件夹。应用内单击下载会处理全部四个文件。

### 数据与网络

- 模型在 `%LOCALAPPDATA%\app.sttranslator.desktop\models`，与安装目录分开。原生 GGML / GGUF 模型不兼容 faster-whisper 的 CTranslate2 权重。
- 下载从 Hugging Face 及其文件分发服务获取，完成后核对 SHA-256。手动导入仅核对文件名和大小，应使用可信模型。模型使用条款见 [SenseVoiceSmall](https://github.com/QwenAudio/SenseVoice/blob/main/MODEL_LICENSE.md)、[Whisper](https://github.com/openai/whisper#license)、[Zhiyi](https://huggingface.co/zhiyi-ime/zhiyi-ime-translator-0.5B) 和 [HY-MT1.5](https://huggingface.co/tencent/HY-MT1.5-1.8B-GGUF/blob/main/License.txt)。
- 实时音频只在内存中分段，不读麦克风。可选的历史记录默认关闭。启用后，最近 20 次任务的文字和输出路径会明文保存在上述数据目录的 `library.json`。关闭保存不会清除旧记录。清空历史不删除字幕。
- 自动和手动检查更新会访问 GitHub Releases，仅读取版本清单。下载安装包、测试模型连接和下载模型也会访问网络。Windows 如缺少 WebView2，安装程序可能联网安装该运行库。
- 翻译和文件处理一次执行一个任务。连续讲话最长约 5 秒分段。气声、重叠对白、音乐可能导致漏字或误识别。持续过载时优先处理较新的声音，可能跳过较早的句子。实时翻译出现重复或过长的异常生成会撤回该句并继续。

## 构建

使用 Windows x64、PowerShell 7、Node 24、稳定版 Rust MSVC、VS 2022 C++ 桌面开发工具和 Windows SDK。让 CMake 可从 PATH 访问，并把 LIBCLANG_PATH 指向含 libclang.dll 的 LLVM bin 目录。构建会用本机头文件生成 Whisper 绑定。

```powershell
npm ci
pwsh -File scripts/prepare-ffmpeg.ps1
pwsh -File scripts/prepare-mt.ps1
pwsh -File scripts/prepare-sense.ps1
pwsh -File scripts/prepare-whisper.ps1
npm run tauri -- build --ci -- --locked
```

安装包位于 `src-tauri/target/release/bundle/nsis/`。开发时运行 `npm run tauri dev`。可用 `pwsh -File scripts/fetch-models.ps1` 将默认权重预下载到 `.build/models/`，再放入应用模型目录。额外模型可使用脚本的 `-Id` 参数选择，例如 `-Id reazon` 或 `-Id kotoba`。应用发布不捆绑模型。

版本以 [Cargo.toml](src-tauri/Cargo.toml) 的 package.version 为准。发布、更新签名和回退见 [发布手册](RELEASE.md)。
