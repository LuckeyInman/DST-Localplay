# Build the minimal Windows runtime in a clean folder, never from the upstream
# Windows binary archive (those EXEs import Packet.dll through FakeTCP).
$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot
$work = Join-Path $project 'target/runtime'
$out = Join-Path $project 'vendor'
New-Item -Force -ItemType Directory $work, $out | Out-Null
$zip = Join-Path $work 'easytier-2.7.2.zip'
if (!(Test-Path $zip)) {
    Invoke-WebRequest 'https://codeload.github.com/EasyTier/EasyTier/zip/refs/tags/v2.7.2' -OutFile $zip
}
if ((Get-FileHash $zip).Hash -ne '776951962e23085ebba0b55414a79a308c869d21b0139fdc03213d8e9a56fc4f') {
    throw 'Unexpected EasyTier source archive'
}
Expand-Archive -LiteralPath $zip -DestinationPath $work -Force
Push-Location (Join-Path $work 'EasyTier-2.7.2')
try {
    $features = 'cli,wireguard,websocket,smoltcp,tun,socks5,kcp,quic,magic-dns,zstd,lzo,upnp,icmp-proxy,management,endpoint-discovery,extended-services,linux-netlink,tcp-hole-punch'
    $env:CARGO_PROFILE_RELEASE_LTO = 'false'
    $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '16'
    cargo +stable build --release --locked -p easytier --no-default-features --features $features --bin easytier-core --bin easytier-cli
    if ($LASTEXITCODE) {throw 'EasyTier build failed'}
    Copy-Item target/release/easytier-core.exe,target/release/easytier-cli.exe -Destination $out -Force
    Copy-Item easytier/third_party/x86_64/wintun.dll -Destination $out -Force
} finally {
    Pop-Location
    Remove-Item Env:CARGO_PROFILE_RELEASE_LTO, Env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS -ErrorAction SilentlyContinue
}
