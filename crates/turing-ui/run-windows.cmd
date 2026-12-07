@echo off
rem Double-click to start the GPUI prototype.
rem Bench: run-windows.cmd --bench %USERPROFILE%\gpui-bench.json   (waits, then writes the JSON)
cd /d "%~dp0"
if "%~1"=="" (start "" turing-ui.exe) else (turing-ui.exe %*)
