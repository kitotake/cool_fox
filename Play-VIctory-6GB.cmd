@echo off
rem Launcher for a 6 GB card (GTX 1660 Super): 1280x720, ray tracing off, Release build, logs on.
rem It holds no setting of its own: every value lives in scripts\play-6gb.ps1 (one copy, so the two
rem cannot disagree). Extra arguments go to that script, e.g.
rem   Play-VIctory-6GB.cmd -RtLeftOut traces      leave the ray-traversal programs out too
rem   Play-VIctory-6GB.cmd -TextureBudgetMB 0     adaptive texture budget instead of the fixed 2500 MB
rem Other modes (measure, shaders, raytracing): Play-VIctory.cmd.
rem VICTORY_EXE picks another victory.exe; the default is target\release\victory.exe of this tree.
setlocal EnableExtensions DisableDelayedExpansion
pushd "%~dp0" >nul 2>&1
if errorlevel 1 (
  echo Could not enter the VIctory folder. 1>&2
  exit /b 1
)
if not defined VICTORY_GAME_DIR if exist "%~dp0..\GTA6.Xbox.v1.0.2.1\game_scarlett_master.exe" set "VICTORY_GAME_DIR=%~dp0..\GTA6.Xbox.v1.0.2.1"
if not defined VICTORY_GAME_DIR if exist "%~dp0..\gta6\game_scarlett_master.exe" set "VICTORY_GAME_DIR=%~dp0..\gta6"
if not exist "%VICTORY_GAME_DIR%\game_scarlett_master.exe" (
  echo Set VICTORY_GAME_DIR to your own dump folder containing game_scarlett_master.exe. 1>&2
  popd
  exit /b 2
)
rem -ExecutionPolicy Bypass applies to this one powershell process only.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-6gb.ps1" -Game "%VICTORY_GAME_DIR%\game_scarlett_master.exe" %*
set "code=%errorlevel%"
popd
exit /b %code%
