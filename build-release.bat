@echo off
REM HybridMC-RS Release Builder for Windows
REM Usage:
REM   build-release.bat                (Build native)
REM   build-release.bat --clean        (Clean and rebuild)

setlocal enabledelayedexpansion

echo.
echo ========================================
echo HybridMC-RS Release Builder
echo ========================================
echo.

REM Set directories
set SCRIPT_DIR=%~dp0
set BUILD_DIR=%SCRIPT_DIR%target\release
set DIST_DIR=%SCRIPT_DIR%dist

REM Parse arguments
set CLEAN_BUILD=0
for %%A in (%*) do (
    if "%%A"=="--clean" set CLEAN_BUILD=1
)

REM Clean if requested
if %CLEAN_BUILD% equ 1 (
    echo Cleaning build directory...
    if exist "%BUILD_DIR%" rmdir /s /q "%BUILD_DIR%"
    if exist "%DIST_DIR%" rmdir /s /q "%DIST_DIR%"
    echo.
)

REM Create dist directory
if not exist "%DIST_DIR%" mkdir "%DIST_DIR%"

REM Check formatting
echo Checking code formatting...
cargo fmt --all -- --check
if errorlevel 1 (
    echo Error: Code is not formatted. Run: cargo fmt --all
    exit /b 1
)
echo.

REM Check linting
echo Running clippy...
cargo clippy --workspace --all-targets --all-features -- -D warnings
if errorlevel 1 (
    echo Error: Clippy found issues
    exit /b 1
)
echo.

REM Run tests
echo Running tests...
cargo test --workspace --all-features
if errorlevel 1 (
    echo Error: Tests failed
    exit /b 1
)
echo.

REM Build release
echo Building release binary...
cargo build --release -p mc_server
if errorlevel 1 (
    echo Error: Build failed
    exit /b 1
)
echo.

REM Copy binary
echo Creating distribution...
if exist "%BUILD_DIR%\mc_server.exe" (
    copy "%BUILD_DIR%\mc_server.exe" "%DIST_DIR%\hybridmc.exe"
    echo Created: dist\hybridmc.exe
)

REM Build launcher
echo Building launcher binary...
cargo build --release -p mc_server --bin hybridmc-launcher
if errorlevel 1 (
    echo Error: Launcher build failed
    exit /b 1
)
echo.

REM Copy launcher
if exist "%BUILD_DIR%\hybridmc-launcher.exe" (
    copy "%BUILD_DIR%\hybridmc-launcher.exe" "%DIST_DIR%\hybridmc-launcher.exe"
    echo Created: dist\hybridmc-launcher.exe
)

REM Create README
(
echo # HybridMC-RS Server
echo.
echo A high-performance Minecraft 1.21.4 server written in Rust with embedded JVM support.
echo.
echo ## Quick Start
echo.
echo ```
echo hybridmc-launcher.exe init
echo hybridmc-launcher.exe up
echo ```
echo.
echo Then connect your Minecraft client to `localhost:25565`.
echo.
echo ## Commands
echo.
echo - `init` - Initialize a new server
echo - `up` - Start the server
echo - `config list` - Show all configuration
echo - `config set KEY VALUE` - Set a configuration value
echo.
) > "%DIST_DIR%\README.md"

echo Created: dist\README.md
echo.
echo ========================================
echo Build Complete!
echo ========================================
echo.
echo Distribution files:
dir /s "%DIST_DIR%"
echo.
echo Next steps:
echo 1. Test: dist\hybridmc-launcher.exe init
echo 2. Run: dist\hybridmc-launcher.exe up
echo 3. Connect Minecraft client to: localhost:25565
echo.

endlocal
