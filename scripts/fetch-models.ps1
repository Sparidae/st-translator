param([ValidateSet('base','hy','small','sense','zhiyi','tiny','medium','turbo','large')][string[]]$Id = @('base','hy','small','sense','zhiyi'))
$ErrorActionPreference = 'Stop'
$dir = Join-Path $PSScriptRoot '../.build/models'
New-Item -Path $dir -ItemType Directory -Force | Out-Null
$whisper = 'ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1'
$models = @{
    tiny = @("$whisper/ggml-tiny-q5_1.bin", '818710568da3ca15689e31a743197b520007872ff9576237bda97bd1b469c3d7')
    medium = @("$whisper/ggml-medium-q5_0.bin", '19fea4b380c3a618ec4723c3eef2eb785ffba0d0538cf43f8f235e7b3b34220f')
    turbo = @("$whisper/ggml-large-v3-turbo-q5_0.bin", '394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2')
    large = @("$whisper/ggml-large-v3-q5_0.bin", 'd75795ecff3f83b5faa89d1900604ad8c780abd5739fae406de19f23ecd98ad1')
    zhiyi = @('zhiyi-ime/zhiyi-ime-translator-0.5B/resolve/505f1b3a329e384b9280c4218b048f43645e7f80/zhiyi-mt-v5-1226-Q4_K_M.gguf', '33aa67c7abf3b9edf1e61383921c9e39bc7b1653de999ce1a47beda275c9e309')
    sense = @('csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/resolve/2365baeacb507f821a0c8120fcee3d484dba7a07/model.int8.onnx','c71f0ce00bec95b07744e116345e33d8cbbe08cef896382cf907bf4b51a2cd51')
    base = @("$whisper/ggml-base-q5_1.bin", '422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898')
    small = @("$whisper/ggml-small-q5_1.bin", 'ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb')
    hy = @('tencent/HY-MT1.5-1.8B-GGUF/resolve/265b2e615a7dc9b06c435dc878829ad99a512ba2/HY-MT1.5-1.8B-Q4_K_M.gguf', '4383ac0c3c8e476de98ff979c2a3f069f8c4fb385e7860cf2d28da896cc477c7')
}
foreach ($key in $Id) {
    $path, $hash = $models[$key]
    $file = Join-Path $dir (Split-Path $path -Leaf)
    if ((Test-Path -LiteralPath $file) -and (Get-FileHash -LiteralPath $file).Hash -eq $hash) { continue }
    Write-Host "Downloading $path"
    curl.exe --fail --location --silent --show-error --retry 3 --connect-timeout 20 --output "$file.part" "https://huggingface.co/$path"
    if ($LASTEXITCODE -ne 0) { throw "Download failed for $key" }
    if ((Get-FileHash -LiteralPath "$file.part").Hash -ne $hash) { throw "SHA256 mismatch for $key" }
    Move-Item -LiteralPath "$file.part" -Destination $file -Force
    Write-Host "Verified $file"
}
