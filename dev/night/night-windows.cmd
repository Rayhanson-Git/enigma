@echo off
rem Enigma's night on Windows (spec/17-footing.md section 3.4). Task Scheduler runs it with the vault as its argument:
rem   schtasks /Create /TN "Enigma night" /SC DAILY /ST 03:30 /TR "\"C:\path\night-windows.cmd\" \"D:\Vault\""
rem ENIGMA_BIN is the full path of enigma-mcp.exe, from the environment or the set line below. ENIGMA_NIGHT_BIN
rem defaults to enigma-night.exe beside it, and NIGHT_HOME, the folder of nightly.log, to this script's folder.
rem shortcut: a vault at the root of a drive is not supported, move it into a folder.
setlocal EnableExtensions DisableDelayedExpansion
rem set "ENIGMA_BIN=C:\path\to\enigma-mcp.exe"
if not defined NIGHT_HOME set "NIGHT_HOME=%~dp0"
set "LOG=%NIGHT_HOME%\nightly.log"
set "VAULT=%~1"
if not defined VAULT (>>"%LOG%" echo night-windows: usage: night-windows.cmd VAULT& exit /b 2)
rem a trailing backslash would escape the closing quote of the argument
if "%VAULT:~-1%"=="\" set "VAULT=%VAULT:~0,-1%"
if not exist "%VAULT%\" (>>"%LOG%" echo night-windows: the vault is not a folder& exit /b 2)
if not defined ENIGMA_BIN (>>"%LOG%" echo night-windows: ENIGMA_BIN is not set& exit /b 2)
if not defined ENIGMA_NIGHT_BIN for %%I in ("%ENIGMA_BIN%") do set "ENIGMA_NIGHT_BIN=%%~dpIenigma-night.exe"
set "ENIGMA_VAULT_PATH=%VAULT%"
if not defined ENIGMA_EXTRACTOR set "ENIGMA_EXTRACTOR=claude"
if not defined ENIGMA_EXTRACTOR_NO_TOOLS set "ENIGMA_EXTRACTOR_NO_TOOLS=1"
set "rc=0"
>>"%LOG%" echo [%date% %time%] night start
rem every step runs; the script exits with the code of the first step that failed
"%ENIGMA_BIN%" switch --restore <nul >>"%LOG%" 2>&1
if not %errorlevel%==0 if %rc%==0 set "rc=%errorlevel%"
"%ENIGMA_BIN%" librarian "%VAULT%" --max-moves 0 >>"%LOG%" 2>&1
if not %errorlevel%==0 if %rc%==0 set "rc=%errorlevel%"
"%ENIGMA_NIGHT_BIN%" stages "%VAULT%" --attended --minutes 20 >>"%LOG%" 2>&1
if not %errorlevel%==0 if not %errorlevel%==3 if %rc%==0 set "rc=%errorlevel%"
"%ENIGMA_NIGHT_BIN%" embed "%VAULT%" --attended --minutes 45 >>"%LOG%" 2>&1
set "erc=%errorlevel%"
if %erc% geq 10 if %erc% leq 14 if %rc%==0 set "rc=%erc%"
rem exit 3 from the program: another embedding run holds the lock and the model server is that run's, so it is
rem not stopped. cmd.exe gives 3 too when the program's folder does not exist: then stop is tried as before.
if %erc%==3 if exist "%ENIGMA_NIGHT_BIN%" goto done
"%ENIGMA_NIGHT_BIN%" stop "%VAULT%" >>"%LOG%" 2>&1
:done
>>"%LOG%" echo [%date% %time%] night done rc=%rc%
exit /b %rc%
