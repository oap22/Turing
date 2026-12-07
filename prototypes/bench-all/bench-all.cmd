@echo off
rem Double-click: benches GPUI, custom wgpu and egui in real windows (about 2 minutes), then shows a table.
rem Keep hands off the mouse and keyboard while the windows run.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0bench-all.ps1"
pause
