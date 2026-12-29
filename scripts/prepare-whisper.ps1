#Requires -Version 7
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path -Parent $PSScriptRoot
$build = New-Item -ItemType Directory -Force -Path "$root/.build/asr018/whisper"
$out = New-Item -ItemType Directory -Force -Path "$root/src-tauri/runtime/whisper"
$revision = '96ec4d9823e9d0211944172da35f9f29134af990'
$source = "whisper.cpp-$revision"

function Get-WhisperDependency($File, $Url, $Sha256) {
    if (!(Test-Path -LiteralPath $File) -or (Get-FileHash -LiteralPath $File).Hash -ne $Sha256) {
        curl.exe -fsSL --retry 3 --output $File $Url
        if ((Get-FileHash -LiteralPath $File).Hash -ne $Sha256) { throw "SHA256 mismatch: $File" }
    }
}

Push-Location -LiteralPath $build.FullName
try {
    Get-WhisperDependency 'whisper-vk.zip' 'https://api.nuget.org/v3-flatcontainer/whisper.net.runtime.vulkan/1.9.6/whisper.net.runtime.vulkan.1.9.6.nupkg' 'd2fcb589269d1a70ae164f1402adba977aad3504579dfb50fe993674527be11e'
    Get-WhisperDependency 'whisper-source.zip' "https://codeload.github.com/ggml-org/whisper.cpp/zip/$revision" 'b11e0931fc90e3186c196f2fb3845a8018a8335db8e31fd03c559adb2bbce084'
    Get-WhisperDependency 'LICENSE-whisper.net' 'https://raw.githubusercontent.com/sandrohanea/whisper.net/eb7fdccbe5cfd3ad2102f7360aed8621c0ea4902/LICENSE' '778628a2167e54fcb03f28957004a45f339386d38dc11243b5a8687efcf82937'
    tar.exe -xf whisper-source.zip "$source/include" "$source/ggml/include" "$source/LICENSE"
    tar.exe -xf whisper-vk.zip 'build/win-x64'
    Copy-Item -Path 'build/win-x64/*.dll', 'LICENSE-whisper.net' -Destination $out.FullName
    Copy-Item -LiteralPath "$source/LICENSE" -Destination "$out/LICENSE-whisper.cpp"

    $vs = & "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe" -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    & "$vs/Common7/Tools/Launch-VsDevShell.ps1" -Arch amd64 -HostArch amd64 -SkipAutomaticLocation
    $crt = Get-Item -Path "$env:VCToolsRedistDir/x64/Microsoft.VC*.CRT"
    foreach ($dll in 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
        Copy-Item -LiteralPath "$crt/$dll" -Destination $out.FullName
    }
    Copy-Item -Path "$env:VCToolsRedistDir/x64/Microsoft.VC*.OpenMP/vcomp140.dll" -Destination $out.FullName

    # The NuGet package contains native libraries but no MSVC import libraries.
    foreach ($name in 'whisper', 'ggml-base-whisper', 'ggml-whisper') {
        $symbols = dumpbin.exe /nologo /exports "$out/$name.dll" | ForEach-Object {
            if ($_ -match '^\s+\d+\s+\w+\s+\w+\s+((?:whisper|ggml)_\w+)$') { $Matches[1] }
        }
        @("LIBRARY $name.dll", 'EXPORTS') + $symbols | Set-Content -Encoding ascii "$name.def"
        lib.exe /nologo /machine:x64 "/def:$name.def" "/out:$name.lib"
    }
    cl.exe /nologo /std:c++17 /utf-8 /O2 /EHsc /MD "/I$source/include" "/I$source/ggml/include" "$root/native/whisper_gpu.cpp" whisper.lib ggml-base-whisper.lib ggml-whisper.lib "/Fe:$out/st-whisper-gpu.exe"
} finally {
    Pop-Location
}
