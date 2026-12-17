@echo off
setlocal
title Building CensorUp-Local
cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust ^(cargo^) was not found. Install it from https://rustup.rs and run this again.
  pause
  exit /b 1
)

REM whisper.cpp is compiled with CMake. Use the one on PATH, or the one that
REM comes with Visual Studio's "C++ CMake tools" if it isn't on PATH.
where cmake >nul 2>nul
if errorlevel 1 (
  for /f "usebackq delims=" %%i in (`"%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -find Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe 2^>nul`) do set "CMAKE=%%i"
)
if not defined CMAKE (
  where cmake >nul 2>nul
  if errorlevel 1 (
    echo CMake was not found. Install it from https://cmake.org/download/ ^(tick "Add to PATH"^),
    echo or add "C++ CMake tools for Windows" in the Visual Studio Installer, then run this again.
    pause
    exit /b 1
  )
)

if not exist "ffmpeg\ffmpeg.exe" (
  echo ffmpeg\ffmpeg.exe is missing. Download the "essentials" build from https://www.gyan.dev/ffmpeg/builds/
  echo and put ffmpeg.exe and ffprobe.exe from its bin folder into the ffmpeg folder here. See README.md.
  pause
  exit /b 1
)

echo Building... the first build compiles whisper.cpp and can take 10-15 minutes.
cd src-tauri
cargo build --release
if errorlevel 1 (
  echo.
  echo Build failed. Scroll up for the first "error" line.
  pause
  exit /b 1
)
cd ..

set "OUT=dist\CensorUp-Local"
if not exist "%OUT%" mkdir "%OUT%"
if not exist "%OUT%\ffmpeg" mkdir "%OUT%\ffmpeg"
if not exist "%OUT%\assets" mkdir "%OUT%\assets"
if not exist "%OUT%\models" mkdir "%OUT%\models"
copy /y "src-tauri\target\release\censorup-local.exe" "%OUT%\CensorUp-Local.exe" >nul
copy /y "ffmpeg\ffmpeg.exe" "%OUT%\ffmpeg\" >nul
copy /y "ffmpeg\ffprobe.exe" "%OUT%\ffmpeg\" >nul
if exist "assets\*" xcopy /y /q /e "assets\*" "%OUT%\assets\" >nul
if exist "models\*.bin" xcopy /y /q "models\*.bin" "%OUT%\models\" >nul

echo.
echo Done! Your app is in: %cd%\%OUT%
echo Run CensorUp-Local.exe from there. Keep the ffmpeg folder next to it.
echo config.ini and a logs folder are created next to it on first launch.
echo The speech model (about 470 MB) downloads into the models folder the first time you censor something.
start "" explorer "%cd%\%OUT%"
pause
