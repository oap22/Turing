@echo off
rem Turing wgpu prototype. DX12 first, falls back to GL. Add --backend gl^|vulkan^|dx12 to force one.
cd /d "%~dp0"
start "" ui-wgpu.exe %*
