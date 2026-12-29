#Requires -Version 7
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path -Parent $PSScriptRoot
$build = New-Item -ItemType Directory -Force -Path "$root/.build/mt"
$out = New-Item -ItemType Directory -Force -Path "$root/src-tauri/runtime/mt"
$tag = 'b13792'
$source = "llama.cpp-$tag"
$binary = "llama-$tag-bin-win-cpu-x64.zip"

function Get-VerifiedArchive($Url, $File, $Sha256) {
    if (!(Test-Path -LiteralPath $File)) {
        curl.exe --fail --location --retry 3 --output $File $Url
    }
    if ((Get-FileHash -LiteralPath $File).Hash -ne $Sha256) {
        throw "SHA256 mismatch: $File"
    }
}

Push-Location -LiteralPath $build.FullName
try {
    Get-VerifiedArchive "https://github.com/ggml-org/llama.cpp/releases/download/$tag/$binary" $binary '1e39b545b983fac538987761af0f28989606d8886d16d9f82e7e79c3afeec4eb'
    Get-VerifiedArchive "https://codeload.github.com/ggml-org/llama.cpp/zip/refs/tags/$tag" "$source.zip" 'cea54702beb311011a7501249228dff62fcc1fcf5c6f9a1ffa909bba9df51e9a'
    tar.exe -xf "$source.zip" "$source/include" "$source/ggml/include" "$source/LICENSE"
    tar.exe -xf $binary -C $out.FullName llama.dll ggml.dll ggml-base.dll 'ggml-cpu-*.dll' libomp.dll LICENSE-LLVM-OpenMP
    Copy-Item -LiteralPath "$source/LICENSE" -Destination "$out/LICENSE-llama.cpp"

    $vs = & "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe" -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    & "$vs/Common7/Tools/Launch-VsDevShell.ps1" -Arch amd64 -HostArch amd64 -SkipAutomaticLocation
    # App-local x64 runtime for st-mt and llama.cpp. Only use the release REDIST directory.
    $crt = Get-Item -Path "$env:VCToolsRedistDir/x64/Microsoft.VC*.CRT"
    # whisper.cpp in the main application also imports the MSVC runtime.
    $desktopCrt = New-Item -ItemType Directory -Force -Path "$build/crt"
    foreach ($dll in 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
        Copy-Item -LiteralPath "$crt/$dll" -Destination $out.FullName
        Copy-Item -LiteralPath "$crt/$dll" -Destination $desktopCrt.FullName
    }

    # The upstream Windows bundle ships DLLs without import libraries.
    foreach ($name in 'llama', 'ggml') {
        $symbols = dumpbin.exe /nologo /exports "$out/$name.dll" | ForEach-Object {
            if ($_ -match '^\s+\d+\s+\w+\s+\w+\s+((?:llama|ggml)_\w+)$') { $Matches[1] }
        }
        @("LIBRARY $name.dll", 'EXPORTS') + $symbols | Set-Content -Encoding ascii "$name.def"
        lib.exe /nologo /machine:x64 "/def:$name.def" "/out:$name.lib"
    }
    cl.exe /nologo /std:c++17 /utf-8 /O2 /EHsc /MD "/I$source/include" "/I$source/ggml/include" "$root/native/translate.cpp" llama.lib ggml.lib "/Fe:$out/st-mt.exe"
} finally {
    Pop-Location
}
