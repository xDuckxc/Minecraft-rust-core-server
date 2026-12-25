@echo off
REM HybridMC-RS Windows launcher (.bat)
REM Developer mode: hybridmc.bat up
REM Config: hybridmc.bat config set MOTD "My Server"

setlocal enabledelayedexpansion

REM Get the directory where this script is located
set ROOT=%~dp0

REM Set defaults
if not defined HYBRIDMC_DATA_DIR (
    set HYBRIDMC_DATA_DIR=%ROOT%local_data
)

if not defined HYBRIDMC_MODE (
    set HYBRIDMC_MODE=auto
)

REM Detect mode
if "%HYBRIDMC_MODE%"=="auto" (
    if exist "%ROOT%Cargo.toml" (
        where cargo >nul 2>nul
        if !errorlevel! equ 0 (
            set HYBRIDMC_MODE=native
        ) else (
            where docker >nul 2>nul
            if !errorlevel! equ 0 (
                set HYBRIDMC_MODE=docker
            ) else (
                echo Error: Rust cargo or Docker is required
                exit /b 127
            )
        )
    ) else (
        where docker >nul 2>nul
        if !errorlevel! equ 0 (
            set HYBRIDMC_MODE=docker
        ) else (
            where cargo >nul 2>nul
            if !errorlevel! equ 0 (
                set HYBRIDMC_MODE=native
            ) else (
                echo Error: Rust cargo or Docker is required
                exit /b 127
            )
        )
    )
)

REM Create data directory if not exists
if not exist "%HYBRIDMC_DATA_DIR%" (
    mkdir "%HYBRIDMC_DATA_DIR%"
)

REM Execute command
if "%HYBRIDMC_MODE%"=="native" (
    if "%1"=="" (
        set CMD=up
    ) else (
        set CMD=%*
    )
    call cargo run -p mc_server -- !CMD!
) else if "%HYBRIDMC_MODE%"=="docker" (
    if "%1"=="" (
        set CMD=up
    ) else (
        set CMD=%*
    )
    docker compose up -d
    if "%CMD%"=="down" (
        docker compose down
    )
) else (
    echo Error: Unknown mode %HYBRIDMC_MODE%
    exit /b 1
)

endlocal
