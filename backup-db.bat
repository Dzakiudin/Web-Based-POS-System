@echo off
setlocal enabledelayedexpansion
title Backup Database - POS System Pro Max

echo ========================================================
echo   Membuat Backup Database POS System Pro Max...
echo ========================================================

set "BACKUP_DIR=%~dp0backups"
if not exist "%BACKUP_DIR%" mkdir "%BACKUP_DIR%"

REM Gunakan PowerShell untuk timestamp aman di semua versi Windows 10/11 (tanpa wmic)
for /f "usebackq delims=" %%I in (`powershell -NoProfile -Command "Get-Date -Format 'yyyy-MM-dd_HHmmss'"`) do set "TIMESTAMP=%%I"
set "BACKUP_FILE=%BACKUP_DIR%\pos_backup_%TIMESTAMP%.sql"

REM Baca DATABASE_URL dari .env lokal (bukan hardcoded password di git)
set "ENV_FILE="
if exist "%~dp0.env" set "ENV_FILE=%~dp0.env"
if not defined ENV_FILE if exist "%~dp0server-rust\.env" set "ENV_FILE=%~dp0server-rust\.env"

if defined ENV_FILE (
    for /f "usebackq tokens=1,* delims==" %%A in ("%ENV_FILE%") do (
        if /i "%%A"=="DATABASE_URL" set "DATABASE_URL=%%B"
    )
)

echo Target file: %BACKUP_FILE%

if defined DATABASE_URL (
    pg_dump "%DATABASE_URL%" -F p -f "%BACKUP_FILE%"
) else (
    if not defined PGHOST set "PGHOST=127.0.0.1"
    if not defined PGPORT set "PGPORT=5432"
    if not defined PGUSER set "PGUSER=postgres"
    if not defined PGDATABASE set "PGDATABASE=pos_db"
    echo [INFO] File .env tidak ditemukan; menggunakan PGHOST=%PGHOST% PGPORT=%PGPORT% PGUSER=%PGUSER% PGDATABASE=%PGDATABASE%
    pg_dump -h "%PGHOST%" -p "%PGPORT%" -U "%PGUSER%" -d "%PGDATABASE%" -F p -f "%BACKUP_FILE%"
)

set "DUMP_EXIT=%ERRORLEVEL%"

REM Validasi exit code dan ukuran file > 0 byte
set "FILE_SIZE=0"
if exist "%BACKUP_FILE%" (
    for %%F in ("%BACKUP_FILE%") do set "FILE_SIZE=%%~zF"
)

if "%DUMP_EXIT%"=="0" if %FILE_SIZE% GTR 0 (
    echo.
    echo [SUKSES] Database berhasil dibackup (%FILE_SIZE% bytes):
    echo %BACKUP_FILE%
    REM Retensi otomatis: hapus backup lebih lama dari 30 hari
    powershell -NoProfile -Command "Get-ChildItem -Path '%BACKUP_DIR%' -Filter 'pos_backup_*.sql' | Where-Object { $_.LastWriteTime -lt (Get-Date).AddDays(-30) } | Remove-Item -Force -ErrorAction SilentlyContinue"
) else (
    if exist "%BACKUP_FILE%" del /f /q "%BACKUP_FILE%" >nul 2>&1
    echo.
    echo [ERROR] Backup gagal (exit=%DUMP_EXIT%, size=%FILE_SIZE%)!
    echo Pastikan file .env berisi DATABASE_URL yang valid, PostgreSQL berjalan, dan pg_dump ada di PATH.
    exit /b 1
)

echo.
timeout /t 5
