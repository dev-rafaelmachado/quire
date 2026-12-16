@echo off
rem The quire command on Windows (TD-20, TD-30): the console helper next to quire.exe answers
rem --help, --version, argument errors, `quire lint`, `status` and `mcp` here and starts the app for the rest.
"%~dp0..\quire-cli.exe" %*
exit /b %ERRORLEVEL%
