# 打包 TD 工程启动器并安装（静默覆盖旧版），装完自动打开。由根目录的 打包安装.bat 调用。
$ErrorActionPreference = 'Stop'
$app = Split-Path -Parent $PSScriptRoot

# Node.js、Rust 装了但不一定在 PATH 里：把常见位置补进来
$extra = @(
    "$env:ProgramFiles\nodejs", "${env:ProgramFiles(x86)}\nodejs", "$env:APPDATA\npm",
    "$env:USERPROFILE\.cargo\bin", "$env:LOCALAPPDATA\Programs\nodejs"
) | Where-Object { $_ -and (Test-Path -LiteralPath $_) }
$env:Path = ($extra -join ';') + ';' + $env:Path

function Need($cmd, $what) {
    if (-not (Get-Command $cmd -ErrorAction SilentlyContinue)) { throw "找不到 $cmd：这台电脑上要先装 $what" }
}
Need 'npm' 'Node.js（nodejs.org）'
Need 'cargo' 'Rust（rustup.rs）'

Set-Location -LiteralPath $app
if (-not (Test-Path -LiteralPath (Join-Path $app 'node_modules'))) {
    Write-Host '第一次打包，先装依赖…'
    npm install
    if ($LASTEXITCODE -ne 0) { throw 'npm install 失败' }
}
Write-Host '正在打包，第一次要下载 ffmpeg，大概几分钟…'
npm run build
if ($LASTEXITCODE -ne 0) { throw '打包失败' }

$setup = Get-ChildItem -LiteralPath (Join-Path $app 'src-tauri\target\release\bundle\nsis') -Filter '*-setup.exe' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $setup) { throw '没找到打好的安装包' }
Write-Host "正在安装 $($setup.Name)…"
Get-Process td-launcher -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 500
$p = Start-Process -FilePath $setup.FullName -ArgumentList '/S' -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "安装程序退出码 $($p.ExitCode)" }

$exe = @("D:\Program Files\TD Launcher\td-launcher.exe", "C:\Program Files\TD Launcher\td-launcher.exe", "$env:LOCALAPPDATA\TD Launcher\td-launcher.exe") | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if ($exe) { Start-Process -FilePath $exe }
Write-Host ''
Write-Host '装好了，启动器已经重新打开。' -ForegroundColor Green
