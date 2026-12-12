@echo off
chcp 936 >nul
cd /d "%~dp0"
title 读取鼠标坐标
echo ============================================
echo   读取屏幕坐标
echo ============================================
echo.
echo 把鼠标移到圣遗物详情面板的五角星上，记下窗口里显示的
echo 屏幕 X / Y，然后填到 01_开始标记.bat 的 --star-x / --star-y。
echo.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0show_mouse.ps1"
pause
