@echo off
rem Double-click to build Diffract for Windows. Output goes to the dist folder.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0build-windows.ps1"
