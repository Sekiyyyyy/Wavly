@echo off
title Wavly — Music, effortlessly fluid.
cd /d "%~dp0"

echo.
echo   =============================================
echo     Wavly — Starting Web App (Direct Mode)
echo   =============================================
echo.

where go >nul 2>nul
if %errorlevel%==0 (
  echo [1/2] Starting Listen Together server on http://localhost:8787 ...
  start "Wavly Party Server" /min cmd /c "cd /d "%~dp0backend" && set PORT=8787 && set JAM_ALLOWED_ORIGINS=http://localhost:5173,http://127.0.0.1:5173 && go run ."
)

echo [2/2] Starting Wavly Web on http://localhost:5173 (Zero-Extension Direct Mode) ...
echo       Opening browser shortly...
start "" cmd /c "timeout /t 3 /nobreak >nul && start http://localhost:5173"

cd /d "%~dp0web"
set VITE_PARTY_SERVER_URL=http://localhost:8787
corepack pnpm --filter @wavly/app dev
