@echo off
rem Runs the SPEC bench in a real window (keep it in front, do not touch the mouse for ~15 s).
rem Writes bench-windows.json (vsync) and bench-windows-novsync.json next to this file.
cd /d "%~dp0"
ui-wgpu.exe --bench bench-windows.json
ui-wgpu.exe --bench bench-windows-novsync.json --no-vsync
type bench-windows.json
echo.
type bench-windows-novsync.json
echo.
pause
