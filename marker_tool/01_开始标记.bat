@echo off
chcp 936 >nul
cd /d "%~dp0"

:: 自动请求管理员权限（yas 要求管理员运行）
net session >nul 2>&1
if %errorLevel% NEQ 0 (
    echo 正在请求管理员权限，请在弹出的窗口点"是"...
    powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -ArgumentList '%*' -Verb RunAs"
    exit /b
)

title 原神圣遗物标记工具
echo ============================================
echo   原神圣遗物标记工具 - 开始标记
echo ============================================
echo.

if not exist yas_marker.exe (
    echo [错误] 没有找到 yas_marker.exe
    echo 请把在线编译得到的 yas_marker.exe 放到本目录。
    echo.
    pause
    exit /b
)

echo 请确认：
echo   1. 原神已打开并进入圣遗物背包
echo   2. 列表已滚动到最顶部
echo   3. targets.txt 已填好要标记的行列
echo.
echo 程序会自动把原神切到前台，然后开始标记。
echo 扫描中按鼠标右键可随时中断。
echo.
pause

yas_marker.exe --file targets.txt %*

echo.
echo 结束。
pause
