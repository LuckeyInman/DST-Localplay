param([switch]$UseVerifiedRuntime)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
if (!$UseVerifiedRuntime) { & ./scripts/Build-Runtime.ps1 }
if ((Get-FileHash vendor/wintun.dll).Hash -ne 'e5da8447dc2c320edc0fc52fa01885c103de8c118481f683643cacc3220dafce') {
    throw 'Unexpected Wintun version'
}
foreach ($exe in 'easytier-core.exe','easytier-cli.exe') {
    # Reject the ordinary Windows release even on PCs which already have Npcap.
    $path = (Resolve-Path "vendor/$exe").Path
    $image = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($path))
    if ($image -match '(?i)packet\.dll\x00') {throw "$exe still references Packet.dll"}
    & $path --version
    if ($LASTEXITCODE) {throw "$exe startup failed"}
}
& ./scripts/Test-Connect.ps1
cargo test --locked
if ($LASTEXITCODE) { throw 'Tests failed' }
cargo build --release --locked
if ($LASTEXITCODE) { throw 'Build failed' }
$app = (Resolve-Path target/release/LocalPlay.exe).Path
$test = Start-Process $app -ArgumentList '--check-runtime' -Wait -PassThru
if ($test.ExitCode -ne 0) {throw 'Embedded runtime failed clean-folder startup check'}
$guest = Start-Process $app -ArgumentList '--check-export' -Wait -PassThru
if ($guest.ExitCode -ne 0) {throw 'Single-file guest failed startup check'}
Write-Host 'Checked embedded runtime and exported standalone guest EXE' 
