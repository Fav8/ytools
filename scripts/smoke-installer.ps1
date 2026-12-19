# Silently installs the built installer, checks that the app opens its window, uninstalls it.
# For CI only: on a normal PC it would replace and then remove the user's own ytools.
$ErrorActionPreference = "Stop"
if (-not $env:CI) { throw "This script removes ytools from the machine: run it only in CI." }

$setup = @(Get-ChildItem "src-tauri/target/release/bundle/nsis/*-setup.exe")
if ($setup.Count -ne 1) { throw "Expected one installer, found $($setup.Count)" }
$dir = Join-Path $env:LOCALAPPDATA "ytools"
$exe = Join-Path $dir "ytools.exe"

function Invoke-Silent($file) {
    $p = Start-Process $file -ArgumentList "/S" -PassThru
    if (-not $p.WaitForExit(180000)) { $p.Kill(); throw "$file did not finish" }
    if ($p.ExitCode -ne 0) { throw "$file exited with code $($p.ExitCode)" }
}

Write-Host "Installing $($setup[0].Name)"
Invoke-Silent $setup[0].FullName
if (-not (Test-Path $exe)) { throw "$exe was not installed" }
foreach ($dll in "msvcp140", "vcruntime140", "vcruntime140_1", "vcomp140") {
    if (-not (Test-Path (Join-Path $dir "vcruntime/$dll.dll"))) { throw "$dll.dll was not installed" }
}

# The app must be native: whisper-cli and the tools are chosen from the app's own architecture.
$bytes = [IO.File]::ReadAllBytes($exe)
$machine = [BitConverter]::ToUInt16($bytes, [BitConverter]::ToInt32($bytes, 0x3C) + 4)
$expected = if ([Runtime.InteropServices.RuntimeInformation]::OSArchitecture -eq "Arm64") { 0xAA64 } else { 0x8664 }
if ($machine -ne $expected) { throw ("Wrong architecture: 0x{0:X}" -f $machine) }

$app = Start-Process $exe -PassThru
$deadline = (Get-Date).AddSeconds(60)
do {
    Start-Sleep -Milliseconds 500
    $app.Refresh()
    if ($app.HasExited) { throw "ytools exited with code $($app.ExitCode)" }
} until ($app.MainWindowTitle -eq "ytools" -or (Get-Date) -gt $deadline)
if ($app.MainWindowTitle -ne "ytools") { throw "The ytools window did not open" }
Start-Sleep -Seconds 5
$app.Refresh()
if ($app.HasExited -or -not $app.Responding) { throw "ytools stopped responding after opening" }
Write-Host "The window is open and responding"
if (-not $app.CloseMainWindow() -or -not $app.WaitForExit(15000)) { throw "ytools did not close" }

Invoke-Silent (Join-Path $dir "uninstall.exe")
# The uninstaller continues in a copy of itself after the first process exits.
$deadline = (Get-Date).AddSeconds(60)
while ((Test-Path $exe) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
if (Test-Path $exe) { throw "ytools.exe is still there after uninstalling" }
Write-Host "Installed, started and uninstalled correctly"
