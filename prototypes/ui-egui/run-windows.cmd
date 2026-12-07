@echo off
rem Turing egui prototype (Windows on Arm). Default renderer: glow (OpenGL on the NVIDIA driver).
rem Try: run-windows.cmd --renderer wgpu   (set WGPU_BACKEND=dx12 first)
rem Bench: run-windows.cmd --bench bench.json
cd /d "%~dp0"
turing-egui.exe %*
