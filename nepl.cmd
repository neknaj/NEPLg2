@echo off
node "%~dp0nodesrc\nepl.mts" %*
exit /b %errorlevel%
