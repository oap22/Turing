@echo off
rem Double-click to start the GPUI prototype.
rem Bench: run-windows.cmd --bench %USERPROFILE%\gpui-bench.json   (waits, then writes the JSON)
cd /d "%~dp0"
if "%~1"=="" (start "" turing-gpui.exe) else (turing-gpui.exe %*)
