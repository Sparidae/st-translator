# Build a signed release on a clean Windows Actions runner. Only the workflow uploads files.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$version = (cargo metadata --no-deps --format-version 1 --manifest-path src-tauri/Cargo.toml | ConvertFrom-Json).packages[0].version
if ($version -notmatch '^\d+\.\d+\.\d+$' -or $env:GITHUB_REF -cne "refs/tags/v$version") {
    throw "Expected Git tag v$version matching Cargo.toml."
}
if (!$env:TAURI_UPDATER_PUBLIC_KEY -or !$env:TAURI_SIGNING_PRIVATE_KEY -or !$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD) {
    throw 'Missing Tauri signing key or updater public key.'
}

$env:TAURI_SIGNING_PRIVATE_KEY = $env:TAURI_SIGNING_PRIVATE_KEY.Trim()
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD.TrimEnd("`r", "`n")
$releases = "https://github.com/$env:GITHUB_REPOSITORY/releases"
$config = Join-Path $env:RUNNER_TEMP 'updater.conf.json'
@{
    bundle = @{ createUpdaterArtifacts = $true }
    plugins = @{
        updater = @{
            pubkey = $env:TAURI_UPDATER_PUBLIC_KEY.Trim()
            endpoints = @("$releases/latest/download/latest.json")
            requireSignedVersion = $true
            windows = @{ installMode = 'passive' }
        }
    }
} | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $config -Encoding utf8NoBOM
npm.cmd run tauri -- build --ci --config $config -- --locked

$bundle = 'src-tauri/target/release/bundle/nsis'
$installer = @(Get-ChildItem -LiteralPath $bundle -File -Filter "*_${version}_x64-setup.exe")
if ($installer.Count -ne 1) { throw 'Expected one matching x64 NSIS installer.' }
$signature = (Get-Content -Raw -LiteralPath "$($installer[0].FullName).sig").Trim()
$out = New-Item -ItemType Directory -Path "$env:RUNNER_TEMP/release-assets"
$name = 'ST-Translator-x64-setup.exe'
Copy-Item -LiteralPath $installer[0].FullName -Destination "$out/$name"
Copy-Item -LiteralPath "$($installer[0].FullName).sig" -Destination "$out/$name.sig"
$hash = (Get-FileHash -LiteralPath "$out/$name").Hash.ToLowerInvariant()
"$hash  $name" | Set-Content -LiteralPath "$out/$name.sha256" -Encoding ascii
Copy-Item -Path '.build/ffmpeg-release/FFmpeg*.tar.gz', '.build/ffmpeg-release/FFmpeg-buildconf.txt' -Destination $out
@{
    version = $version
    platforms = @{
        'windows-x86_64' = @{
            url = "$releases/download/v$version/$name"
            signature = $signature
        }
    }
} | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath "$out/latest.json" -Encoding utf8NoBOM
