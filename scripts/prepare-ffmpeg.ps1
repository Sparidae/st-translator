#Requires -Version 7
param([switch]$ReleaseSources)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$root = Split-Path -Parent $PSScriptRoot
$cache = Join-Path $root '.build/ffmpeg'
$output = Join-Path $root 'src-tauri/runtime/ffmpeg'
New-Item -ItemType Directory -Force -Path $cache, $output | Out-Null

function Get-VerifiedFile($name, $url, $sha256) {
    $file = Join-Path $cache $name
    if (!(Test-Path -LiteralPath $file) -or (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $sha256) {
        Invoke-WebRequest -Uri $url -OutFile $file -MaximumRetryCount 2
        if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $sha256) {
            throw "SHA256 mismatch: $name"
        }
    }
    return $file
}

# Month-end releases are retained longer than daily snapshots.
$tag = 'autobuild-2026-11-30-12-45'
$build = 'ffmpeg-n8.1.3-1018-g945159fc5b-win64-lgpl-8.1'
$repo = 'https://github.com/FFmpeg-Builds/FFmpeg-Builds'
$url = "$repo/releases/download/$tag/$build.zip"
$revision = '945159fc5ba05803b630b64bfe62ace6d50b85ad'
$zip = Get-VerifiedFile "$build.zip" $url 'a38f0e8a61686838186ac51e7b81afe3e23a5950b5e9346b38114689da8e02bc'
$gpl = Get-VerifiedFile 'COPYING.GPLv3' "https://raw.githubusercontent.com/FFmpeg/FFmpeg/$revision/COPYING.GPLv3" '8ceb4b9ee5adedde47b31e975c1d90c73ad27b6b165a1dcd80c7c545eb65b903'
$archive = [System.IO.Compression.ZipFile]::OpenRead($zip)
try {
    foreach ($entry in 'bin/ffmpeg.exe', 'LICENSE.txt') {
        $item = $archive.GetEntry("$build/$entry")
        [System.IO.Compression.ZipFileExtensions]::ExtractToFile($item, (Join-Path $output $item.Name), $true)
    }
} finally {
    $archive.Dispose()
}
Copy-Item -LiteralPath $gpl -Destination $output
@"
FFmpeg (https://ffmpeg.org/), copyright the FFmpeg developers
Unmodified standalone Windows executable distributed under LGPLv3 or later.
License texts: LICENSE.txt and COPYING.GPLv3.
Binary: $url
Source: https://github.com/FFmpeg/FFmpeg/tree/$revision
Build scripts and dependencies: $repo/tree/$tag
Build variant: win64 lgpl 8.1
"@ | Set-Content -LiteralPath (Join-Path $output 'SOURCE.txt') -Encoding utf8

if ($ReleaseSources) {
    $scripts = 'c749f2e6531ef8ff4b83c5babe7af739d5243aa6'
    $sources = New-Item -ItemType Directory -Force -Path "$root/.build/ffmpeg-release"
    $cache = $sources.FullName
    Get-VerifiedFile "FFmpeg-$revision.tar.gz" "https://codeload.github.com/FFmpeg/FFmpeg/tar.gz/$revision" '5c7e577c1b820fb0f7f22354878e540cd08a025125b893e55bfc8d4dc200647a' | Out-Null
    Get-VerifiedFile "FFmpeg-Builds-$scripts.tar.gz" "https://codeload.github.com/FFmpeg-Builds/FFmpeg-Builds/tar.gz/$scripts" 'ab069bc6e1e6929c1693620ce5c1d183994b3695ddfecb2709af214833486f17' | Out-Null
    & "$output/ffmpeg.exe" -hide_banner -buildconf 2>&1 | Set-Content -LiteralPath "$sources/FFmpeg-buildconf.txt" -Encoding utf8NoBOM
}
