# 打包前准备 ffmpeg：安装包里内置一份，给「案例视频加水印」用。已经有了就跳过。
# 来源：Gyan 的 Windows 正式版（essentials），带 libx264 / NVIDIA 编码 / aac。许可证 GPLv3，见同目录 LICENSE.txt。
$ErrorActionPreference = 'Stop'
$ver = '8.0'
$dir = Join-Path $PSScriptRoot '..\src-tauri\resources\ffmpeg'
$exe = Join-Path $dir 'ffmpeg.exe'
if (Test-Path -LiteralPath $exe) { Write-Host "ffmpeg 已经在了：$exe"; exit 0 }
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$url = "https://github.com/GyanD/codexffmpeg/releases/download/$ver/ffmpeg-$ver-essentials_build.zip"
$zip = Join-Path $env:TEMP "ffmpeg-$ver-essentials.zip"
Write-Host "正在下载 ffmpeg $ver（约 100 MB）…"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
Invoke-WebRequest -Uri $url -OutFile $zip -UseBasicParsing
Add-Type -AssemblyName System.IO.Compression.FileSystem
$z = [IO.Compression.ZipFile]::OpenRead($zip)
try {
    foreach ($e in $z.Entries) {
        if ($e.FullName -like '*/bin/ffmpeg.exe') { [IO.Compression.ZipFileExtensions]::ExtractToFile($e, $exe, $true) }
        if ($e.FullName -like '*/LICENSE') { [IO.Compression.ZipFileExtensions]::ExtractToFile($e, (Join-Path $dir 'LICENSE.txt'), $true) }
    }
} finally { $z.Dispose() }
Remove-Item -LiteralPath $zip -Force
if (-not (Test-Path -LiteralPath $exe)) { throw '压缩包里没找到 ffmpeg.exe' }
Write-Host "ffmpeg 准备好了：$exe"
