#Requires -Version 7
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path -Parent $PSScriptRoot
$build = New-Item -ItemType Directory -Force -Path "$root/.build/sense"
$out = New-Item -ItemType Directory -Force -Path "$root/src-tauri/runtime/sense"
$tag = 'v2.0.4'
$package = "sherpa-onnx-$tag-win-x64-shared-MD-Release-no-tts-lib"
$source = "https://raw.githubusercontent.com/k2-fsa/sherpa-onnx/$tag"
$ort = 'https://raw.githubusercontent.com/microsoft/onnxruntime/v1.28.2'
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
    Get-SenseDependency "$package.tar.bz2" "https://github.com/k2-fsa/sherpa-onnx/releases/download/$tag/$package.tar.bz2" 'ef80beb418fa56d12c5863397848de3b3dd4fac1e61b7f8dc682174f1ea30ae4'
    Get-SenseDependency 'c-api.h' "$source/sherpa-onnx/c-api/c-api.h" '584fab7e0a2e5efc2655fcf181f5949bf2fb506fbec0994c042cdf57b3ed277b'
    Get-SenseDependency 'LICENSE-sherpa-onnx' "$source/LICENSE" 'cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30'
    Get-SenseDependency 'LICENSE-onnxruntime' "$ort/LICENSE" '2f07c72751aed99790b8a4869cf2311df85a860b22ded05fa22803587a48922c'
    Get-SenseDependency 'ThirdPartyNotices.txt-onnxruntime' "$ort/ThirdPartyNotices.txt" '0e07b95f3a8d6230037707c5c4a2b554d12c4cb67369669ac255635528ffcee2'
    Get-SenseDependency 'tokens.txt' "$voice/tokens.txt" 'f449eb28dc567533d7fa59be34e2abca8784f771850c78a47fb731a31429a1dc'
    Get-SenseDependency 'LICENSE' "$voice/LICENSE" '221c6df10b0931a5629adad671ea48fb7747e034c414b6d2bfa275bc3dd4ea17'
    Get-SenseDependency 'MODEL_LICENSE.md' 'https://huggingface.co/FunAudioLLM/SenseVoiceSmall/resolve/af041d3fdb11c1d2e2ea3e2f6bff6c2833be9bd3/MODEL_LICENSE.md' '43e61671aac902b3b60ca4f86f66c0e2b682f1326140ff3a7a7f602b184d8f91'
    tar.exe -xf "$package.tar.bz2"
    Copy-Item -LiteralPath "$package/lib/sherpa-onnx-c-api.dll", "$package/lib/onnxruntime.dll", "$package/lib/onnxruntime_providers_shared.dll", 'LICENSE-sherpa-onnx', 'LICENSE-onnxruntime', 'tokens.txt', 'MODEL_LICENSE.md' -Destination $out.FullName
    Copy-Item -LiteralPath 'ThirdPartyNotices.txt-onnxruntime' -Destination "$out/ThirdPartyNotices-onnxruntime.txt"
    Copy-Item -LiteralPath 'LICENSE' -Destination "$out/LICENSE-tokens"
    @"
SenseVoiceSmall by FunAudioLLM / FunASR, Alibaba Group
https://huggingface.co/FunAudioLLM/SenseVoiceSmall
INT8 ONNX conversion and tokens: $voice/tokens.txt
sherpa-onnx: https://github.com/k2-fsa/sherpa-onnx/releases/tag/$tag
ONNX Runtime: https://github.com/microsoft/onnxruntime/tree/v1.28.2
"@ | Set-Content -LiteralPath "$out/SOURCE.txt" -Encoding utf8

    $vs = & "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe" -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    & "$vs/Common7/Tools/Launch-VsDevShell.ps1" -Arch amd64 -HostArch amd64 -SkipAutomaticLocation
    $crt = Get-Item -Path "$env:VCToolsRedistDir/x64/Microsoft.VC*.CRT"
    foreach ($dll in 'msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
        Copy-Item -LiteralPath "$crt/$dll" -Destination $out.FullName
    }
    cl.exe /nologo /std:c++17 /utf-8 /O2 /EHsc /MD /I. "$root/native/sense.cpp" "$package/lib/sherpa-onnx-c-api.lib" "/Fe:$out/st-sense.exe"
} finally {
    Pop-Location
}
