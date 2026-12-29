# Builds Diffract for Windows: a standalone Diffract.exe plus installers.
# Run build-windows.cmd (double-click) or: powershell -ExecutionPolicy Bypass -File build-windows.ps1
$ErrorActionPreference = 'Continue'
Set-Location $PSScriptRoot
$log = Join-Path $PSScriptRoot 'build-log.txt'
"Diffract Windows build started $(Get-Date -Format s)" | Out-File $log -Encoding utf8

function Say($msg) {
    Write-Host ""
    Write-Host "== $msg" -ForegroundColor Cyan
    "== $msg" | Out-File $log -Append -Encoding utf8
}

function Run($cmd) {
    # Through cmd so cargo's progress on stderr is not treated as an error.
    # Show each line and append it to the log; only the exit code is returned.
    cmd /c "$cmd 2>&1" | ForEach-Object {
        Write-Host $_
        "$_" | Out-File $log -Append -Encoding utf8
    }
    return $LASTEXITCODE
}

function Fail($msg) {
    Say "FAILED: $msg"
    Write-Host ""
    Read-Host "Press Enter to close"
    exit 1
}

# 1. Rust with the MSVC toolchain.
if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) {
    Fail "Rust is not installed. Install it from https://rustup.rs, then run this again."
}
Say "Checking the Rust MSVC toolchain"
if ((Run "rustup toolchain install stable-x86_64-pc-windows-msvc --profile minimal") -ne 0) {
    Fail "Could not install the Rust MSVC toolchain."
}
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-msvc'
Run "rustc --version" | Out-Null

# 2. Visual C++ build tools (the MSVC linker).
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vc = $null
if (Test-Path $vswhere) {
    $vc = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
}
if (-not $vc) {
    Fail "Visual C++ build tools were not found. Install 'Build Tools for Visual Studio' with the 'Desktop development with C++' workload (https://visualstudio.microsoft.com/visual-cpp-build-tools/), then run this again."
}
Say "Visual C++ build tools: $vc"

# 3. cargo-packager, which makes the installers.
$haveCli = (cmd /c "cargo packager --version 2>nul") -match '0\.11'
if (-not $haveCli) {
    Say "Installing cargo-packager (first time only, takes a few minutes)"
    if ((Run 'cargo install cargo-packager --version "^0.11" --locked') -ne 0) { Fail "Could not install cargo-packager." }
}

# 4. Build. The installers go to dist.
Say "Building Diffract (the first build takes several minutes)"
if ((Run "cargo build --release --locked -p diffract") -ne 0) { Fail "The build failed. Details are in build-log.txt." }
Say "Making the installers"
if ((Run "cargo packager --release -p diffract --formats nsis,wix") -ne 0) { Fail "The installers could not be made. Details are in build-log.txt." }

# 5. Add the standalone program.
$dist = Join-Path $PSScriptRoot 'dist'
New-Item -ItemType Directory -Force -Path $dist | Out-Null
Copy-Item (Join-Path $PSScriptRoot 'target\release\diffract.exe') (Join-Path $dist 'Diffract.exe') -Force
Say "DONE. Results are in $dist"
Get-ChildItem $dist -File | ForEach-Object { "   $($_.Name)  ($([math]::Round($_.Length / 1MB, 1)) MB)" } |
    ForEach-Object { Write-Host $_; $_ | Out-File $log -Append -Encoding utf8 }
Start-Process explorer.exe $dist
Write-Host ""
Read-Host "Press Enter to close"
