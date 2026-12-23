@echo off
setlocal
rem Copies every plugin built by `cargo xtask build` into the standard VST3
rem folder, where every edition of Ableton Live looks for VST3 plugins.
rem That folder is system-wide, so this asks Windows for administrator
rem rights. Close Live first.

rem The wildcard must come last in a tasklist filter ("Ableton Live*").
tasklist /FI "IMAGENAME eq Ableton Live*" /NH 2>NUL | "%SystemRoot%\System32\findstr.exe" /I /C:"Ableton Live" >NUL
if not errorlevel 1 (
    echo Ableton Live is running. Close it first so the plugin file is not locked.
    pause
    exit /b 1
)

net session >NUL 2>&1
if errorlevel 1 (
    echo Asking Windows for administrator rights to write to the VST3 folder...
    powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
    exit /b
)

set "SRC=%~dp0target\bundled"
set "DST=%CommonProgramFiles%\VST3"
set FOUND=0

for /D %%P in ("%SRC%\*.vst3") do (
    set FOUND=1
    xcopy /E /I /Y "%%P" "%DST%\%%~nxP" >NUL
    if errorlevel 1 (
        echo Copy failed for %%~nxP. If it says "sharing violation", a program
        echo still has the plugin open: close Live ^(and any other audio app^) and retry.
        pause
        exit /b 1
    )
    echo Installed %%~nxP to "%DST%".
)

if %FOUND%==0 (
    echo No plugin found in "%SRC%". Build it first: cargo xtask build
    pause
    exit /b 1
)

echo Start Live: it finds new plugins when it starts.
echo If it doesn't, check Settings ^> Plug-Ins ^> "Use VST3 Plug-In System Folders" is on.
pause
