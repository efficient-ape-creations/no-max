@echo off
setlocal EnableDelayedExpansion
rem One-time setup: installs what building these plugins needs, using
rem Windows' own package manager (winget), then checks the project builds.
rem Safe to run again: anything already installed is skipped.
rem   - Git
rem   - Visual Studio Build Tools, C++ workload (Rust uses its linker)
rem   - Rust (rustup), and the Rust version this project pins
cd /d "%~dp0"

echo NO-Max setup
echo ============
echo.

where winget >NUL 2>&1
if errorlevel 1 (
    echo winget is missing. Install "App Installer" from the Microsoft Store,
    echo then run this again.
    pause
    exit /b 1
)

rem winget's first run may ask you to accept its source terms: type Y.
rem After each install the tool is looked for again, rather than trusting
rem winget's exit code (it reports an error for "already installed").

rem --- Git
where git >NUL 2>&1
if errorlevel 1 (
    echo [install] Git
    winget install --id Git.Git -e --source winget
    if exist "%ProgramFiles%\Git\cmd\git.exe" set "PATH=%ProgramFiles%\Git\cmd;%PATH%"
    where git >NUL 2>&1
    if errorlevel 1 goto :failed
) else (
    echo [ ok ] Git
)

rem --- C++ build tools
set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
set HAVE_CPP=0
if exist "%VSWHERE%" (
    for /f "usebackq delims=" %%I in (`"%VSWHERE%" -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set HAVE_CPP=1
)
if %HAVE_CPP%==0 (
    echo [install] Visual Studio Build Tools with C++ ^(a large download; Windows may ask for permission^)
    winget install --id Microsoft.VisualStudio.2022.BuildTools -e --source winget --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
    if exist "%VSWHERE%" (
        for /f "usebackq delims=" %%I in (`"%VSWHERE%" -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set HAVE_CPP=1
    )
    if !HAVE_CPP!==0 goto :no_cpp
) else (
    echo [ ok ] C++ build tools
)

rem --- Rust
set "NOMAX_RUSTUP=%USERPROFILE%\.cargo\bin\rustup.exe"
set "NOMAX_CARGO=%USERPROFILE%\.cargo\bin\cargo.exe"
if not exist "%NOMAX_RUSTUP%" (
    echo [install] Rust ^(rustup^)
    winget install --id Rustlang.Rustup -e --source winget
) else (
    echo [ ok ] Rust ^(rustup^)
)
if not exist "%NOMAX_RUSTUP%" (
    echo rustup was installed but isn't at "%NOMAX_RUSTUP%". Open a new terminal and run this again.
    pause
    exit /b 1
)

rem This window's PATH predates a fresh install; the build calls cargo by name.
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

rem --- The Rust version in rust-toolchain.toml
for /f "tokens=2 delims==" %%V in ('findstr /b "channel" rust-toolchain.toml') do set "CHANNEL=%%~V"
set "CHANNEL=%CHANNEL: =%"
set "CHANNEL=%CHANNEL:"=%"
"%NOMAX_RUSTUP%" toolchain list | findstr /b /c:"%CHANNEL%" >NUL
if errorlevel 1 (
    echo [install] Rust %CHANNEL% with rustfmt and clippy
    "%NOMAX_RUSTUP%" toolchain install %CHANNEL% --profile minimal --component rustfmt,clippy
    if errorlevel 1 goto :failed
) else (
    echo [ ok ] Rust %CHANNEL%
)

echo.
echo Checking that everything builds. The first time takes a few minutes.
echo.
"%NOMAX_CARGO%" xtask check
if errorlevel 1 (
    echo.
    echo The tools are installed, but the check failed: see above.
    pause
    exit /b 1
)

echo.
echo Setup done. Next:
echo   cargo xtask build      builds the plugins into target\bundled
echo   install.cmd            copies them into Live's VST3 folder
echo If "cargo" isn't found in an already-open terminal, open a new one.
pause
exit /b 0

:no_cpp
echo.
echo The C++ build tools still aren't there. If Visual Studio or its Build
echo Tools were already installed, winget won't add the C++ part: open
echo "Visual Studio Installer", click Modify, tick "Desktop development
echo with C++", install, then run setup.cmd again.
pause
exit /b 1

:failed
echo.
echo Installing failed: see the message above. Fix it and run setup.cmd again.
pause
exit /b 1
