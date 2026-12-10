@echo off
title Menyoo DX12 - Universal Installer
(
    powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\install.ps1" -Interactive %*
    if errorlevel 1 (
        echo.
        echo Installer stopped with an error. Check the message above.
        echo.
        if not defined MENYOO_NO_PAUSE pause
        exit /b 1
    ) else (
        echo.
        if not defined MENYOO_NO_PAUSE pause
        exit /b 0
    )
)
