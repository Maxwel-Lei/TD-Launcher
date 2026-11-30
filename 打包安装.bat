@echo off
chcp 65001 >nul
rem 双击：打包 TD 工程启动器并安装（静默覆盖旧版），装完自动打开。
rem 第一次会自动下载内置的 ffmpeg（约 100 MB）。需要电脑上装了 Node.js 和 Rust。
cd /d "%~dp0app"
if not exist node_modules (
  echo 第一次打包，先装依赖…
  call npm install || goto fail
)
echo 正在打包，大概一两分钟…
call npm run build || goto fail
echo 正在安装…
taskkill /IM td-launcher.exe /F >nul 2>&1
for %%f in ("src-tauri\target\release\bundle\nsis\*-setup.exe") do "%%~f" /S
if exist "D:\Program Files\TD Launcher\td-launcher.exe" (start "" "D:\Program Files\TD Launcher\td-launcher.exe") else if exist "C:\Program Files\TD Launcher\td-launcher.exe" (start "" "C:\Program Files\TD Launcher\td-launcher.exe")
echo.
echo 装好了，启动器已经重新打开。
timeout /t 5 >nul
exit /b 0
:fail
echo.
echo 打包没成功，把上面的报错发给 Claude。
pause
exit /b 1
