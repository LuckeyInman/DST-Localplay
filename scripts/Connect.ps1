# Windows PowerShell 5.1. LocalPlay supplies only numeric game, port and clipboard sequence values.
$ErrorActionPreference = 'Stop'
function Find-Action($game, $stage, $text) {
    $t = $text.ToLowerInvariant() -replace '[\s\-·:：.…]',''
    switch ($game) {
        0 {
            if ($t -match '^(浏览游戏|創建遊戲|瀏覽遊戲|创建游戏|创建世界|浏览服务器|browsegames|hostgame|hostagame)$') {return 'console'}
        }
        1 {
            if ($t -match '^(加入局域网游戏|加入局域网农场|加入區域網路遊戲|加入局域网|joinlangame|joinlan)$') {return 'join'}
            if ($stage -eq 0 -and $t -match '^(合作|合作模式|多人合作|coop)$') {return 'next'}
        }
        2 {
            if ($stage -lt 2 -and $t -match '^(请输入服务器ip地址|输入服务器ip地址|请输入ip地址|输入ip地址|輸入伺服器ip位址|enterserveripaddress|enterserverip|enteripaddress)$') {return 'address'}
            if ($t -match '^(请输入服务器端口|输入服务器端口|请输入端口|输入端口|輸入伺服器連接埠|enterserverport|enterport)$') {return 'port'}
            if ($stage -lt 2 -and $t -match '^(通过ip加入|通過ip加入|通过ip地址加入|joinviaip)$') {return 'join'}
            if ($stage -eq 0 -and $t -match '^(多人模式|多人游戏|multiplayer)$') {return 'next'}
        }
        3 {
            if ($t -match '^(joingame|joinark|加入游戏|加入方舟|加入遊戲|createorresumegame|创建或恢复游戏)$') {return 'console'}
        }
    }
    return ''
}
function Await-Result($op, [type]$type) {
    $task = $script:asTask.MakeGenericMethod($type).Invoke($null,@($op))
    if (!$task.Wait(6000)) {throw 'OCR timeout'}
    return $task.GetAwaiter().GetResult()
}
function Read-Menu($rect) {
    $img = [Drawing.Bitmap]::new($rect.W,$rect.H)
    $gfx = [Drawing.Graphics]::FromImage($img)
    $mem = [IO.MemoryStream]::new()
    $stream = [Windows.Storage.Streams.InMemoryRandomAccessStream]::new()
    $writer = [Windows.Storage.Streams.DataWriter]::new($stream)
    $bitmap = $null
    try {
        $gfx.CopyFromScreen($rect.X,$rect.Y,0,0,$img.Size)
        $img.Save($mem,[Drawing.Imaging.ImageFormat]::Png)
        $writer.WriteBytes($mem.ToArray())
        $null = Await-Result ($writer.StoreAsync()) ([uint32])
        $null = $writer.DetachStream()
        $stream.Seek(0)
        $decoder = Await-Result ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
        $bitmap = Await-Result ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
        return Await-Result ($script:engine.RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult])
    } finally {
        if ($bitmap) {$bitmap.Dispose()}
        $writer.Dispose()
        $stream.Dispose()
        $mem.Dispose()
        $gfx.Dispose()
        $img.Dispose()
    }
}
function Add-WindowHelper {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class LPWindow {
    [StructLayout(LayoutKind.Sequential)] public struct Box {public int X,Y,W,H;}
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out int pid);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd, out Box box);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd, ref Box box);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x,int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags,int x,int y,uint data,UIntPtr extra);
    [DllImport("user32.dll")] static extern void keybd_event(byte key,byte scan,uint flags,UIntPtr extra);
    [DllImport("user32.dll")] static extern short GetAsyncKeyState(int key);
    public static Box Area(IntPtr hwnd) {
        Box box;
        if (!GetClientRect(hwnd,out box) || !ClientToScreen(hwnd,ref box)) return new Box();
        return box;
    }
    [DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber();
    [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(uint thread);
    [DllImport("user32.dll")] static extern int GetKeyboardLayoutList(int count,[Out] IntPtr[] list);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr hwnd,uint msg,IntPtr w,IntPtr l);
    [DllImport("imm32.dll")] static extern IntPtr ImmGetDefaultIMEWnd(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr hwnd,uint msg,IntPtr w,IntPtr l,uint flags,uint timeout,out UIntPtr result);
    static bool EnglishLayout(IntPtr h) {return (h.ToInt64() & 1023)==9;}
    static bool Ready(IntPtr hwnd,Box rect) {
        if(hwnd!=GetForegroundWindow() || !rect.Equals(Area(hwnd))) return false;
        foreach(int k in new int[]{1,2,13,16,17,18,91,92}) if(GetAsyncKeyState(k)<0) return false;
        return true;
    }
    public static bool English(IntPtr hwnd,Box rect) {
        if(!Ready(hwnd,rect)) return false;
        int pid;
        uint thread=GetWindowThreadProcessId(hwnd,out pid);
        if(thread==0) return false;
        if(EnglishLayout(GetKeyboardLayout(thread))) return true;
        IntPtr[] layouts=new IntPtr[GetKeyboardLayoutList(0,null)];
        int n=GetKeyboardLayoutList(layouts.Length,layouts);
        for(int i=0;i<n;i++) {
            if(!EnglishLayout(layouts[i])) continue;
            // WM_INPUTLANGCHANGEREQUEST targets the game, never the desktop.
            if(!Ready(hwnd,rect)) return false;
            if(!PostMessageW(hwnd,0x50,IntPtr.Zero,layouts[i])) continue;
            for(int j=0;j<10;j++) {
                System.Threading.Thread.Sleep(50);
                if(!Ready(hwnd,rect)) return false;
                if(EnglishLayout(GetKeyboardLayout(thread))) return true;
            }
        }
        // Chinese IME with no English layout: request direct input and verify.
        IntPtr ime=ImmGetDefaultIMEWnd(hwnd);
        UIntPtr state;
        return ime!=IntPtr.Zero && Ready(hwnd,rect) &&
            SendMessageTimeoutW(ime,0x283,(IntPtr)6,IntPtr.Zero,2,300,out state)!=IntPtr.Zero &&
            SendMessageTimeoutW(ime,0x283,(IntPtr)5,IntPtr.Zero,2,300,out state)!=IntPtr.Zero &&
            state==UIntPtr.Zero;
    }
    [StructLayout(LayoutKind.Sequential)] struct Input {
        public uint type,align; public ushort key,scan; public uint flags,time; public UIntPtr extra;
        // INPUT union must also fit MOUSEINPUT on Windows x64.
        public ulong padding;
    }
    [DllImport("user32.dll")] static extern uint SendInput(uint count,Input[] keys,int size);
    public static int InputSize() {return Marshal.SizeOf(typeof(Input));}
    static Input Key(ushort vk,bool up) {
        return new Input {type=1,key=vk,flags=up?2u:0u};
    }
    public static bool Tap(IntPtr hwnd,Box rect,ushort vk,bool ctrl,uint seq) {
        if(!Ready(hwnd,rect) || GetClipboardSequenceNumber()!=seq || seq==0) return false;
        Input[] keys=ctrl ? new Input[]{Key(17,false),Key(vk,false),Key(vk,true),Key(17,true)}
                         : new Input[]{Key(vk,false),Key(vk,true)};
        return SendInput((uint)keys.Length,keys,InputSize())==keys.Length;
    }
    public static bool Act(IntPtr hwnd,Box before,bool console,int x,int y) {
        Box now=Area(hwnd);
        if (!now.Equals(before) || hwnd!=GetForegroundWindow()) return false;
        foreach(int k in new int[]{1,2,16,17,18,91,92}) if(GetAsyncKeyState(k)<0) return false;
        if(console) {
            keybd_event(192,41,0,UIntPtr.Zero);
            keybd_event(192,41,2,UIntPtr.Zero);
        } else {
            if(x<0 || x>=now.W || y<0 || y>=now.H || !SetCursorPos(now.X+x,now.Y+y)) return false;
            System.Threading.Thread.Sleep(100);
            if(hwnd!=GetForegroundWindow()) return false;
            mouse_event(2,0,0,0,UIntPtr.Zero);
            System.Threading.Thread.Sleep(50);
            mouse_event(4,0,0,0,UIntPtr.Zero);
        }
        return true;
    }
}
'@
}
function Start-Guide {
    $game = [int]$env:LP_GAME
    $names = @('dontstarve_steam','Stardew Valley','Terraria','ArkAscended')
    if ($game -lt 0 -or $game -gt 3) {return 2}
    Add-Type -AssemblyName System.Drawing
    Add-Type -AssemblyName System.Runtime.WindowsRuntime
    Add-WindowHelper
    $null = [LPWindow]::SetProcessDPIAware()
    $null = [Windows.Storage.Streams.InMemoryRandomAccessStream,Windows.Storage.Streams,ContentType=WindowsRuntime]
    $null = [Windows.Storage.Streams.DataWriter,Windows.Storage.Streams,ContentType=WindowsRuntime]
    $null = [Windows.Graphics.Imaging.BitmapDecoder,Windows.Graphics.Imaging,ContentType=WindowsRuntime]
    $null = [Windows.Graphics.Imaging.SoftwareBitmap,Windows.Graphics.Imaging,ContentType=WindowsRuntime]
    $null = [Windows.Media.Ocr.OcrEngine,Windows.Foundation,ContentType=WindowsRuntime]
    $null = [Windows.Media.Ocr.OcrResult,Windows.Foundation,ContentType=WindowsRuntime]
    $script:asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
        $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
    } | Select-Object -First 1
    $script:engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
    if (!$script:engine) {return 2}
    $seq = [uint32]$env:LP_SEQ
    $port = [uint16]$env:LP_PORT
    if (!$seq -or !$port) {return 2}
    $stage = 0
    $previous = ''
    $deadline = [datetime]::UtcNow.AddMinutes(3)
    while ([datetime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds 950
        $hw = [LPWindow]::GetForegroundWindow()
        $owner = 0
        $null = [LPWindow]::GetWindowThreadProcessId($hw,[ref]$owner)
        $proc = Get-Process -Id $owner -ErrorAction SilentlyContinue
        if (($previous -or $stage) -and $hw -ne $lastWindow) {return 6}
        if (!$proc -or $proc.ProcessName -ne $names[$game] -or $proc.MainWindowHandle -ne $hw) {$previous='';continue}
        $lastWindow = $hw
        $rect = [LPWindow]::Area($hw)
        if ($rect.W -lt 480 -or $rect.H -lt 320) {continue}
        if ([LPWindow]::GetClipboardSequenceNumber() -ne $seq) {return 4}
        $result = Read-Menu $rect
        $hit = ''
        foreach ($line in $result.Lines) {
            $action = Find-Action $game $stage $line.Text
            $b = $line.Words[0].BoundingRect
            # The farm title menu often has several buttons on a single line.
            if (!$action -and $game -eq 1 -and $stage -eq 0 -and $line.Text -match 'New|Load|新建|载入|加载') {
                foreach ($word in $line.Words) {
                    if ((Find-Action 1 0 $word.Text) -eq 'next') {
                        $action = 'next'
                        $b = $word.BoundingRect
                        break
                    }
                }
            }
            if (!$action) {continue}
            $x = [int]($b.X + $b.Width/2)
            $y = [int]($b.Y + $b.Height/2)
            $hit = "$hw/$action/$x/$y"
            if ($previous -eq $hit) {
                if ([LPWindow]::GetClipboardSequenceNumber() -ne $seq) {return 4}
                if (![LPWindow]::English($hw,$rect)) {return 5}
                if ($action -in 'console','next','join') {
                    if (![LPWindow]::Act($hw,$rect,($action -eq 'console'),$x,$y)) {return 6}
                    Start-Sleep -Milliseconds 850
                }
                if ($action -eq 'next' -or ($game -eq 2 -and $action -eq 'join')) {
                    $stage = 1
                    $hit = ''
                } else {
                    if (![LPWindow]::English($hw,$rect)) {return 5}
                    if ($action -ne 'console') {
                        if (![LPWindow]::Tap($hw,$rect,65,$true,$seq)) {return 6}
                        Start-Sleep -Milliseconds 120
                    }
                    if ($action -eq 'port') {
                        foreach ($digit in $port.ToString().ToCharArray()) {
                            if (![LPWindow]::Tap($hw,$rect,[int]$digit,$false,$seq)) {return 6}
                            Start-Sleep -Milliseconds 90
                        }
                    } elseif (![LPWindow]::Tap($hw,$rect,86,$true,$seq)) {return 6}
                    Start-Sleep -Milliseconds 350
                    if (![LPWindow]::Tap($hw,$rect,13,$false,$seq)) {return 6}
                    if ($action -ne 'address') {return 0}
                    $stage = 2
                    $hit = ''
                }
            }
            break
        }
        $previous = $hit
    }
    return 3
}
if ($MyInvocation.InvocationName -ne '.' -and $env:LP_GAME -match '^[0123]$') {
    try {exit (Start-Guide)} catch {Write-Error $_;exit 2}
}
