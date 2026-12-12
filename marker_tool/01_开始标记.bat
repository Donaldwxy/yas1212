@echo on
cd /d "%~dp0"
yas_marker.exe --file targets.txt %*
