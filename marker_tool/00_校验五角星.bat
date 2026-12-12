@echo off
chcp 936 >nul
cd /d "%~dp0"

:: 自动请求管理员权限
net session >nul 2>&1
if %errorLevel% neq 0 (
    echo 正在请求管理员权限...
    powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
    exit /b
)

title 校验五角星位置
echo ============================================
echo   校验模式：检测工具能否找到五角星
echo ============================================
echo.
echo 步骤：
echo   1. 打开原神，进入圣遗物背包，列表滚到最顶部
echo   2. 保持原神窗口，运行本脚本
echo   3. 脚本自动切到原神、点开第1件圣遗物，
echo      扫描黄色五角星并把鼠标停在坐标上 8 秒供你核对
echo   4. 全程不会点击五角星、不会标记任何圣遗物
echo.
echo 按任意键开始...
pause >nul

yas_marker.exe --check --star-x 1464 --star-y 413

echo.
pause
