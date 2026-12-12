@echo on
cd /d "%~dp0"
yas_marker.exe --file targets.txt --star-relative --star-x 1464 --star-y 368 %*
