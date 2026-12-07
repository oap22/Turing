@echo off
rem Double-click: starts turingd in WSL if needed, then the terminal pane. Args pass through, e.g. --delay-ms 80
cd /d "%~dp0"
wsl.exe -d Ubuntu -- /home/owen/code/research/Turing/prototypes/term/scripts/ensure-turingd.sh
for /f "delims=" %%f in ('dir /b /o-d termpane-*.exe') do (set EXE=%%f& goto :run)
:run
if "%~1"=="" (start "" %EXE% --state-dir \\wsl.localhost\Ubuntu\home\owen\.local\state\turing --delay-ms 80) else (start "" %EXE% --state-dir \\wsl.localhost\Ubuntu\home\owen\.local\state\turing %*)
