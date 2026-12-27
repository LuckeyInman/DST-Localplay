$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$zip = Join-Path $PSScriptRoot 'easytier-windows-x86_64-v2.7.2.zip'
if (!(Test-Path $zip)) {
    Invoke-WebRequest "https://github.com/EasyTier/EasyTier/releases/download/v2.7.2/easytier-windows-x86_64-v2.7.2.zip" -OutFile $zip -UseBasicParsing
}
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne 'db80fa6721df18cd2a11df9a9ee5061fc39d6ce2ffca005f213eb2b5d9c8bc95') {
    throw 'EasyTier ZIP hash mismatch'
}
New-Item -ItemType Directory -Force vendor | Out-Null
Expand-Archive -LiteralPath $zip -DestinationPath vendor -Force
foreach ($file in 'easytier-core.exe','easytier-cli.exe','wintun.dll') {
    Copy-Item "vendor/easytier-windows-x86_64/$file" vendor -Force
}
& ./scripts/Test-Connect.ps1
cargo test --locked
if ($LASTEXITCODE) { throw 'Tests failed' }
cargo build --release --locked
if ($LASTEXITCODE) { throw 'Build failed' }
Write-Host 'Built target/release/LocalPlay.exe'
