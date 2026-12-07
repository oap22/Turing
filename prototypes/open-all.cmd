@echo off
rem Double-click: opens GPUI, custom wgpu, egui and the terminal side by side.
cd /d "%~dp0"
start "" /d "%~dp0gpui" turing-gpui.exe
start "" /d "%~dp0ui-wgpu" ui-wgpu.exe
start "" /d "%~dp0egui" turing-egui.exe
call "%~dp0term\run-windows.cmd"
