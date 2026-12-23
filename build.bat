@echo off
setlocal
call "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul
if errorlevel 1 (
    echo Failed to load MSVC Build Tools environment.
    exit /b 1
)

echo Running unit tests...
"%USERPROFILE%\.cargo\bin\cargo.exe" test --offline
if errorlevel 1 exit /b 1

echo Building optimized release binary...
"%USERPROFILE%\.cargo\bin\cargo.exe" build --release --offline
if errorlevel 1 exit /b 1

echo.
echo Build complete: target\release\strata-explorer.exe
