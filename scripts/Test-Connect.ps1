$ErrorActionPreference='Stop'
. "$PSScriptRoot/Connect.ps1"
$cases=@(
    @(0,0,'浏览游戏','console'),
    @(0,0,'Browse Games','console'),
    @(0,0,'删除世界',''),
    @(1,0,'Co-op','next'),
    @(1,1,'合作',''),
    @(1,1,'加入局域网游戏','join'),
    @(1,1,'Join LAN Game','join'),
    @(1,1,'载入',''),
    @(1,1,'Join LAN Game...','join'),
    @(2,0,'多人模式','next'),
    @(2,1,'Join via IP','join'),
    @(2,1,'Player 1',''),
    @(2,1,'Enter Server IP Address:', 'address'),
    @(2,1,'输入服务器IP地址：','address'),
    @(2,2,'输入服务器IP地址：',''),
    @(2,2,'Enter Server Port:', 'port'),
    @(2,2,'输入服务器端口','port'),
    @(2,2,'Enter Server Password:', ''),
    @(1,1,'输入服务器端口',''),
    @(3,0,'Enter Server IP Address:', ''),
    @(3,0,'JOIN GAME','console'),
    @(3,0,'Join Game Now','')
)
foreach ($case in $cases) {
    $actual=Find-Action $case[0] $case[1] $case[2]
    if ($actual -ne $case[3]) {throw "Unexpected action for $case : $actual"}
}
Write-Output "$($cases.Count) menu tests passed"

Add-WindowHelper
if ([LPWindow]::InputSize() -ne 40) {throw 'Unexpected Windows x64 INPUT layout'}
$dummy = [LPWindow+Box]::new()
if ([LPWindow]::Tap([IntPtr]::Zero,$dummy,13,$false,0)) {throw 'Invalid input target accepted'}
Write-Output 'Checked x64 input bindings and invalid target guard'
