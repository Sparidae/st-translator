#Requires -Version 7
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path -Parent $PSScriptRoot
$build = New-Item -ItemType Directory -Force -Path "$root/.build/mt"
$out = New-Item -ItemType Directory -Force -Path "$root/src-tauri/runtime/mt"
$tag = 'b13793'
$source = "llama.cpp-$tag"
$binary = "llama-$tag-bin-win-vulkan-x64.zip"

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
    Get-VerifiedArchive "https://github.com/ggml-org/llama.cpp/releases/download/$tag/$binary" $binary '28b10b5de1dda70fd482254c165fc43b081ff696482aab792651de31e6ef547d'
    Get-VerifiedArchive "https://codeload.github.com/ggml-org/llama.cpp/zip/refs/tags/$tag" "$source.zip" 'a4377a5f7f2b9ad1a327017092170ed5ef1fa2a42918fde461a85fd279ed09e7'
    tar.exe -xf "$source.zip" "$source/include" "$source/ggml/include" "$source/src/llama-ext.h" "$source/src/llama-arch.h" "$source/LICENSE"
    tar.exe -xf $binary -C $out.FullName llama.dll ggml.dll ggml-base.dll 'ggml-cpu-*.dll' libomp.dll LICENSE-LLVM-OpenMP
    # Keep Vulkan outside the automatic CPU backend search path.
    $vulkan = New-Item -ItemType Directory -Force -Path "$out/vulkan"
    tar.exe -xf $binary -C $vulkan.FullName ggml-vulkan.dll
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
    foreach ($name in 'llama', 'ggml', 'ggml-base') {
        $symbols = dumpbin.exe /nologo /exports "$out/$name.dll" | ForEach-Object {
            if ($_ -match '^\s+\d+\s+\w+\s+\w+\s+((?:llama|ggml)_\w+|\?llama_get_memory_breakdown@@\S+)$') { $Matches[1] }
        }
        @("LIBRARY $name.dll", 'EXPORTS') + $symbols | Set-Content -Encoding ascii "$name.def"
        lib.exe /nologo /machine:x64 "/def:$name.def" "/out:$name.lib"
    }
    cl.exe /nologo /std:c++17 /utf-8 /O2 /EHsc /MD "/I$source/include" "/I$source/ggml/include" "/I$source/src" "$root/native/translate.cpp" llama.lib ggml.lib ggml-base.lib "/Fe:$out/st-mt.exe"
} finally {
    Pop-Location
}
