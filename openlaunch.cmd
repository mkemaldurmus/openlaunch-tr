@echo off
rem OpenLaunch-TR launcher (cmd.exe) - keeps the window open after the
rem command finishes unless OPENLAUNCH_NO_PAUSE=1.
rem
rem Usage:
rem   openlaunch.cmd                  start the web GUI on 127.0.0.1:8080
rem   openlaunch.cmd repl             interactive terminal
rem   openlaunch.cmd <command> ...    run one CLI command
rem
rem Looks for target\release\openlaunch-cli.exe then target\debug.
setlocal
set "ROOT=%~dp0"
set "EXE=%ROOT%target\release\openlaunch-cli.exe"
if not exist "%EXE%" set "EXE=%ROOT%target\debug\openlaunch-cli.exe"
if not exist "%EXE%" goto :missing
if "%~1"=="" goto :web

"%EXE%" %*
set "RC=%ERRORLEVEL%"
call :pause
exit /b %RC%

:web
"%EXE%" web 127.0.0.1:8080
set "RC=%ERRORLEVEL%"
call :pause
exit /b %RC%

:missing
echo openlaunch-cli.exe not built yet; run: cargo build --release --offline --locked 1>&2
call :pause
exit /b 1

:pause
if "%OPENLAUNCH_NO_PAUSE%"=="1" goto :eof
pause
goto :eof
