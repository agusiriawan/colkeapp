@echo off
setlocal
title ColkeApp - Windows Safe Mode Launcher

cd /d "%~dp0"

if not exist "%~dp0ColkeApp.exe" (
    echo [ERROR] ColkeApp.exe tidak ditemukan di folder ini.
    echo Pastikan Anda sudah klik kanan file ZIP lalu pilih "Extract All" terlebih dahulu!
    echo.
    pause
    exit /b 1
)

echo ============================================================
echo   ColkeApp - Windows Safe Mode (WARP Software Renderer)
echo ============================================================
echo Menjalankan ColkeApp.exe --software (kompatibel laptop lama / VM / driver VGA standar)...
echo.

"%~dp0ColkeApp.exe" --software
if errorlevel 1 (
    echo.
    echo [INFO] Mode WARP gagal. Mencoba mode OpenGL (--glow)...
    "%~dp0ColkeApp.exe" --glow
)

if errorlevel 1 (
    echo.
    echo [ERROR] ColkeApp gagal dijalankan.
    if exist "%APPDATA%\ColkeApp\startup-error.log" (
        echo --- Isi startup-error.log ---
        type "%APPDATA%\ColkeApp\startup-error.log"
        echo -----------------------------
    )
    echo.
    pause
)
endlocal
