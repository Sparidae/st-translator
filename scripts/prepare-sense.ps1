#Requires -Version 7
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path -Parent $PSScriptRoot
$build = New-Item -ItemType Directory -Force -Path "$root/.build/sense"
$out = New-Item -ItemType Directory -Force -Path "$root/src-tauri/runtime/sense"
$source = 'sherpa-onnx-2.0.4'
$nuget = 'https://api.nuget.org/v3-flatcontainer'
$ort = 'microsoft.ml.onnxruntime.directml.1.24.4.nupkg'
$dml = 'microsoft.ai.directml.1.15.4.nupkg'
$voice = 'https://huggingface.co/csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/resolve/2365baeacb507f821a0c8120fcee3d484dba7a07'

function Get-SenseDependency($File, $Url, $Sha256) {
    if (!(Test-Path -LiteralPath $File) -or (Get-FileHash -LiteralPath $File).Hash -ne $Sha256) {
        curl.exe -fsSL --retry 3 --output $File $Url
        if ((Get-FileHash -LiteralPath $File).Hash -ne $Sha256) {
            throw "SHA256 mismatch: $File"
        }
    }
}

Push-Location -LiteralPath $build.FullName
try {
    Get-SenseDependency 'sherpa-onnx-v2.0.4.tar.gz' 'https://codeload.github.com/k2-fsa/sherpa-onnx/tar.gz/refs/tags/v2.0.4' 'f3688e5c97c6f2bf8cfd2bcfb4740005373a281054663162c52b026eebca2de1'
    Get-SenseDependency $ort "$nuget/microsoft.ml.onnxruntime.directml/1.24.4/$ort" '57e9f11b73437bef7a309496135d4c1f96b1a8e9ddba60013fa27bfc1d788681'
    Get-SenseDependency $dml "$nuget/microsoft.ai.directml/1.15.4/$dml" '4e7cb7ddce8cf837a7a75dc029209b520ca0101470fcdf275c1f49736a3615b9'
    Get-SenseDependency 'tokens.txt' "$voice/tokens.txt" 'f449eb28dc567533d7fa59be34e2abca8784f771850c78a47fb731a31429a1dc'
    Get-SenseDependency 'LICENSE-tokens' "$voice/LICENSE" '221c6df10b0931a5629adad671ea48fb7747e034c414b6d2bfa275bc3dd4ea17'
    Get-SenseDependency 'MODEL_LICENSE.md' 'https://huggingface.co/FunAudioLLM/SenseVoiceSmall/resolve/af041d3fdb11c1d2e2ea3e2f6bff6c2833be9bd3/MODEL_LICENSE.md' '43e61671aac902b3b60ca4f86f66c0e2b682f1326140ff3a7a7f602b184d8f91'
    tar.exe -xf sherpa-onnx-v2.0.4.tar.gz
    New-Item -ItemType Directory -Force -Path ort,dml | Out-Null
    tar.exe -xf $ort -C ort build/native/include runtimes/win-x64/native LICENSE ThirdPartyNotices.txt
    tar.exe -xf $dml -C dml include/DirectML.h bin/x64-win/DirectML.dll bin/x64-win/DirectML.lib LICENSE.txt ThirdPartyNotices.txt
    Copy-Item -LiteralPath dml/include/DirectML.h -Destination ort/build/native/include

    # The stock Windows binaries omit DML. Upstream session.cc silently falls back
    # to CPU if DML setup fails. Ask ORT for a GPU and propagate initialization errors.
    $session = "$source/sherpa-onnx/csrc/session.cc"
    $text = Get-Content -LiteralPath $session -Raw
    $start = $text.IndexOf('      int32_t device_id = 0;', $text.IndexOf('case Provider::kDirectML:'))
    $end = $text.IndexOf('#else', $start)
    $directml = @"
      // ST Translator: require a hardware GPU in DirectML mode.
      const void *api = nullptr;
      Ort::ThrowOnError(Ort::GetApi().GetExecutionProviderApi("DML", ORT_API_VERSION, &api));
      OrtDmlDeviceOptions options{OrtDmlPerformancePreference::HighPerformance, OrtDmlDeviceFilter::Gpu};
      Ort::ThrowOnError(static_cast<const OrtDmlApi *>(api)->SessionOptionsAppendExecutionProvider_DML2(sess_opts, &options));

"@
    ($text.Substring(0, $start) + $directml + $text.Substring($end)) | Set-Content -LiteralPath $session -NoNewline -Encoding utf8

    $vs = & "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe" -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    & "$vs/Common7/Tools/Launch-VsDevShell.ps1" -Arch amd64 -HostArch amd64 -SkipAutomaticLocation
    $options = @(
        "-DFETCHCONTENT_SOURCE_DIR_ONNXRUNTIME=$build/ort", "-DFETCHCONTENT_SOURCE_DIR_DIRECTML=$build/dml",
        '-DCMAKE_BUILD_TYPE=Release', '-DCMAKE_TRY_COMPILE_CONFIGURATION=Release',
        '-DSHERPA_ONNX_ENABLE_DIRECTML=ON', '-DBUILD_SHARED_LIBS=ON', '-DSHERPA_ONNX_USE_STATIC_CRT=OFF',
        '-DSHERPA_ONNX_ENABLE_BINARY=OFF', '-DSHERPA_ONNX_ENABLE_TTS=OFF', '-DSHERPA_ONNX_ENABLE_SPEAKER_DIARIZATION=OFF',
        '-DSHERPA_ONNX_ENABLE_PORTAUDIO=OFF', '-DSHERPA_ONNX_ENABLE_WEBSOCKET=OFF',
        '-DSHERPA_ONNX_USE_PRE_INSTALLED_ONNXRUNTIME_IF_AVAILABLE=OFF'
    )
    cmake.exe -S $source -B build -A x64 @options
    cmake.exe --build build --config Release --target sherpa-onnx-c-api --parallel 2

    Copy-Item -LiteralPath 'build/bin/Release/sherpa-onnx-c-api.dll', 'dml/bin/x64-win/DirectML.dll', 'tokens.txt', 'MODEL_LICENSE.md', 'LICENSE-tokens' -Destination $out.FullName
    Copy-Item -Path 'ort/runtimes/win-x64/native/*.dll' -Destination $out.FullName
    Copy-Item -LiteralPath "$source/LICENSE" -Destination "$out/LICENSE-sherpa-onnx"
    Copy-Item -LiteralPath 'ort/LICENSE' -Destination "$out/LICENSE-onnxruntime"
    Copy-Item -LiteralPath 'ort/ThirdPartyNotices.txt' -Destination "$out/ThirdPartyNotices-onnxruntime.txt"
    Copy-Item -LiteralPath 'dml/LICENSE.txt' -Destination "$out/LICENSE-DirectML.txt"
    Copy-Item -LiteralPath 'dml/ThirdPartyNotices.txt' -Destination "$out/ThirdPartyNotices-DirectML.txt"
    Get-ChildItem -File -Path 'build/_deps/*-src/LICENSE*', 'build/_deps/*-src/COPYING*', 'build/_deps/kissfft-src/LICENSES/BSD-3-Clause' | ForEach-Object {
        "=== $($_.Directory.Name)/$($_.Name) ==="
        Get-Content -LiteralPath $_.FullName -Raw
    } | Set-Content -LiteralPath "$out/ThirdPartyNotices-sherpa-onnx.txt" -Encoding utf8
    @"
SenseVoiceSmall by FunAudioLLM / FunASR, Alibaba Group
https://huggingface.co/FunAudioLLM/SenseVoiceSmall
INT8 ONNX conversion and tokens: $voice/tokens.txt
ReazonSpeech K2 v2 by Reazon Human Interaction Lab (Apache 2.0, see LICENSE-sherpa-onnx)
https://huggingface.co/reazon-research/reazonspeech-k2-v2
sherpa-onnx v2.0.4 (modified session.cc for explicit hardware GPU selection and error reporting)
https://github.com/k2-fsa/sherpa-onnx/releases/tag/v2.0.4
Eigen 5.0.1 source: https://gitlab.com/libeigen/eigen/-/tree/5.0.1
Microsoft.ML.OnnxRuntime.DirectML 1.24.4 and Microsoft.AI.DirectML 1.15.4 from NuGet
"@ | Set-Content -LiteralPath "$out/SOURCE.txt" -Encoding utf8

    # ORT 1.24.4 raises an access violation while optimizing the SenseVoice INT8 graph on DirectML.
    'GraphOptimizationLevel=1' | Set-Content -LiteralPath "$out/sense-int8-dml.cfg" -Encoding ascii
    $crt = Get-Item -Path "$env:VCToolsRedistDir/x64/Microsoft.VC*.CRT"
    foreach ($dll in 'msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
        Copy-Item -LiteralPath "$crt/$dll" -Destination $out.FullName
    }
    cl.exe /nologo /std:c++17 /utf-8 /O2 /EHsc /MD /Iort/build/native/include "/I$source/sherpa-onnx/c-api" "$root/native/sense.cpp" ort/runtimes/win-x64/native/onnxruntime.lib build/lib/Release/sherpa-onnx-c-api.lib "/Fe:$out/st-sense.exe"
} finally {
    Pop-Location
}
