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
# Some transitive build scripts run before EasyTier's own protoc detection.
$proto = Join-Path $work 'protoc-29.3-win64.zip'
if (!(Test-Path $proto)) {
    Invoke-WebRequest 'https://github.com/protocolbuffers/protobuf/releases/download/v29.3/protoc-29.3-win64.zip' -OutFile $proto
}
if ((Get-FileHash $proto).Hash -ne '57ea59e9f551ad8d71ffaa9b5cfbe0ca1f4e720972a1db7ec2d12ab44bff9383') {
    throw 'Unexpected protoc archive'
}
Expand-Archive -LiteralPath $proto -DestinationPath "$work/protoc" -Force
$env:PROTOC = (Resolve-Path "$work/protoc/bin/protoc.exe").Path
$env:PROTOC_INCLUDE = (Resolve-Path "$work/protoc/include").Path
$env:PATH = "$(Split-Path $env:PROTOC);$env:PATH"
& $env:PROTOC --version
if ($LASTEXITCODE) {throw 'protoc startup failed'}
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
