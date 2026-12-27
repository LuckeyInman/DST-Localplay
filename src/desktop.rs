use super::*;
use std::{
    ffi::OsStr,
    mem::*,
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::PathBuf,
    process::{Command, Stdio},
    ptr::*,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    Security::Cryptography::*,
    System::{DataExchange::*, LibraryLoader::*, Memory::*, Threading::*},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
fn w(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}
fn rand() -> u128 {
    let mut b = [0; 16];
    assert_eq!(
        unsafe {
            BCryptGenRandom(
                null_mut(),
                b.as_mut_ptr(),
                16,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        },
        0
    );
    u128::from_le_bytes(b)
}
const STATUS: u32 = WM_APP + 99;
const HIDE: u32 = 0x08000000;
struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn command(dir: &Temp, name: &str) -> Command {
    let mut c = Command::new(dir.0.join(name));
    c.current_dir(&dir.0)
        .creation_flags(HIDE)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::null());
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().to_ascii_uppercase().starts_with("ET_") {
            c.env_remove(k);
        }
    }
    c
}
// Only the networking process needs elevation. Exit when the owning window goes away.
unsafe fn worker(h: HWND, pid: u32, r: Room, slot: u16) -> std::io::Result<()> {
    let mut owner = 0;
    GetWindowThreadProcessId(h, &mut owner);
    if owner != pid || pid == 0 || !r.valid_slot(slot) {
        return Ok(());
    }
    let parent = OpenProcess(0x100000, 0, pid);
    if parent.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    let mut buf = [0; 260];
    if SHGetFolderPathW(
        null_mut(),
        CSIDL_PROGRAM_FILES as i32,
        null_mut(),
        0,
        buf.as_mut_ptr(),
    ) != 0
    {
        return Err(std::io::Error::other("folder"));
    }
    let root = String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap()]);
    let path = PathBuf::from(root).join(format!("LocalPlay-{:032x}", rand()));
    std::fs::create_dir(&path)?;
    let dir = Temp(path);
    std::fs::write(
        dir.0.join("easytier-core.exe"),
        include_bytes!("../vendor/easytier-core.exe"),
    )?;
    std::fs::write(
        dir.0.join("easytier-cli.exe"),
        include_bytes!("../vendor/easytier-cli.exe"),
    )?;
    std::fs::write(
        dir.0.join("wintun.dll"),
        include_bytes!("../vendor/wintun.dll"),
    )?;
    let rpc = std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .to_string();
    let addr = r.ip(slot);
    let network = r.network();
    let mut core = command(&dir, "easytier-core.exe")
        .env("ET_NETWORK_SECRET", &r.key)
        .args([
            "--bind-device",
            "false",
            "--network-name",
            &network,
            "--hostname",
            if slot == 1 { "Host" } else { "Player" },
            "-i",
            &format!("{addr}/{}", r.prefix()),
            "--manual-routes",
            &format!("{}/{}", r.ip(0), r.prefix()),
            "--relay-network-whitelist",
            &network,
            "-l",
            &format!("{}", 20000 + rand() % 20000),
            "-r",
            &rpc,
            "-p",
            &endpoint(&r.node),
        ])
        .spawn()?;
    let mut count = 0;
    while WaitForSingleObject(parent, 1500) == WAIT_TIMEOUT
        && IsWindow(h) != 0
        && matches!(core.try_wait(), Ok(None))
    {
        count += 1;
        let mut state = 0;
        if std::net::UdpSocket::bind((addr.as_str(), 0)).is_ok() {
            state = 1;
            if let Ok(mut cli) = command(&dir, "easytier-cli.exe")
                .args(["-p", &rpc, "peer"])
                .stdout(Stdio::piped())
                .spawn()
            {
                if WaitForSingleObject(std::os::windows::io::AsRawHandle::as_raw_handle(&cli), 2500)
                    != WAIT_OBJECT_0
                {
                    let _ = cli.kill();
                }
                if let Ok(out) = cli.wait_with_output() {
                    if r.peer(&String::from_utf8_lossy(&out.stdout), slot) {
                        count = 0;
                        state = 2
                    }
                }
            }
        }
        PostMessageW(h, STATUS, state, count);
    }
    let _ = core.kill();
    let _ = core.wait();
    CloseHandle(parent);
    Ok(())
}
unsafe fn copy(h: HWND, s: &str) -> bool {
    let v = w(s);
    if OpenClipboard(h) == 0 {
        return false;
    }
    let m = GlobalAlloc(GMEM_MOVEABLE, v.len() * 2);
    let mut ok = false;
    if !m.is_null() {
        let p = GlobalLock(m) as *mut u16;
        if !p.is_null() {
            copy_nonoverlapping(v.as_ptr(), p, v.len());
            GlobalUnlock(m);
            ok = EmptyClipboard() != 0 && !SetClipboardData(13, m).is_null();
        }
        if !ok {
            GlobalFree(m);
        }
    }
    CloseClipboard();
    ok
}
unsafe fn set(h: HWND, id: i32, s: &str) {
    SetWindowTextW(GetDlgItem(h, id), w(s).as_ptr());
}
unsafe fn get(h: HWND, id: i32) -> String {
    let mut v = [0; 512];
    let n = GetWindowTextW(GetDlgItem(h, id), v.as_mut_ptr(), 512);
    String::from_utf16_lossy(&v[..n as usize])
}
unsafe fn msg(h: HWND, s: &str) {
    MessageBoxW(
        h,
        w(s).as_ptr(),
        w("LocalPlay").as_ptr(),
        MB_ICONINFORMATION,
    );
}
fn pref() -> std::io::Result<PathBuf> {
    let root =
        std::env::var_os("LOCALAPPDATA").ok_or_else(|| std::io::Error::other("LocalAppData"))?;
    Ok(PathBuf::from(root).join("LocalPlay").join("node.txt"))
}
fn save_node(node: &str) -> std::io::Result<()> {
    if !valid_node(node) {
        return Err(std::io::Error::other(
            "格式应为 域名:端口 或 tcp/udp/ws/wss://域名:端口",
        ));
    }
    store_node(&pref()?, node)
}
fn saved_node() -> String {
    pref()
        .and_then(std::fs::read_to_string)
        .ok()
        .filter(|v| valid_node(v))
        .unwrap_or_else(|| DEFAULT_NODE.into())
}
fn protect(input: &[u8], encrypt: bool) -> std::io::Result<Vec<u8>> {
    if input.is_empty() || input.len() > 16000 {
        return Err(std::io::Error::other("配置长度错误"));
    }
    unsafe {
        let src = CRYPT_INTEGER_BLOB {
            cbData: input.len() as u32,
            pbData: input.as_ptr() as _,
        };
        let mut out: CRYPT_INTEGER_BLOB = zeroed();
        let ok = if encrypt {
            CryptProtectData(
                &src,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &src,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as _);
        Ok(bytes)
    }
}
fn unseal(blob: &[u8]) -> Option<Room> {
    let data = protect(blob, false).ok()?;
    Room::parse(std::str::from_utf8(&data).ok()?)
}
fn save_profile(r: &Room) -> std::io::Result<()> {
    let path = pref()?.with_file_name("custom.dat");
    std::fs::create_dir_all(path.parent().unwrap())?;
    let data = protect(r.code().as_bytes(), true)?;
    let tmp = path.with_extension(format!("{:032x}.tmp", rand()));
    std::fs::write(&tmp, data)?;
    std::fs::rename(tmp, path)
}
unsafe fn fields(h: HWND) -> Option<Room> {
    let g = SendMessageW(GetDlgItem(h, 10), CB_GETCURSEL, 0, 0) as usize;
    let Ok(port) = get(h, 11).trim().parse::<u16>() else {
        msg(h, "请输入正确端口。");
        return None;
    };
    match Room::custom(
        g,
        port,
        get(h, 12).trim(),
        get(h, 41).trim(),
        &get(h, 42),
        get(h, 43).trim(),
        get(h, 44).trim(),
    ) {
        Ok(r) => Some(r),
        Err(e) => {
            msg(h, e);
            None
        }
    }
}
unsafe fn restore(h: HWND, r: &Room) {
    SendMessageW(GetDlgItem(h, 10), CB_SETCURSEL, r.game, 0);
    set(h, 11, &r.port.to_string());
    set(h, 12, &r.node);
    if let Some(f) = &r.fixed {
        set(h, 41, &r.id);
        set(h, 42, &r.key);
        set(h, 43, &f.home.to_string());
        set(h, 44, &f.guest.map(|g| g.to_string()).unwrap_or_default());
    }
}
unsafe fn export(h: HWND, r: &Room) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut current = r.clone();
    if let Some(f) = &r.fixed {
        current = Room::custom(
            r.game,
            r.port,
            &r.node,
            &r.id,
            &r.key,
            &f.home.to_string(),
            get(h, 44).trim(),
        )
        .map_err(std::io::Error::other)?;
    }
    let r = &current;
    let mut file = [0u16; 1024];
    let suffix = r
        .fixed
        .as_ref()
        .and_then(|f| f.guest)
        .map(|addr| format!("-{addr}"))
        .unwrap_or_default();
    let name = w(format!("LocalPlay-{}-Join{suffix}.zip", GAMES[r.game].0));
    file[..name.len()].copy_from_slice(&name);
    let filter = w("ZIP (*.zip)\0*.zip\0");
    let ext = w("zip");
    let title = w("保存朋友包 · 内含网络密码，仅私发给信任的朋友");
    let mut dlg = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: h,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrDefExt: ext.as_ptr(),
        lpstrTitle: title.as_ptr(),
        Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..zeroed()
    };
    if GetSaveFileNameW(&mut dlg) == 0 {
        return Ok(());
    }
    let path = PathBuf::from(std::ffi::OsString::from_wide(
        &file[..file.iter().position(|c| *c == 0).unwrap()],
    ));
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        return Err(std::io::Error::other("请使用 .zip 后缀"));
    }
    let exe = std::fs::read(std::env::current_exe()?)?;
    let mut out = std::io::Cursor::new(Vec::new());
    write_pack(&mut out, &exe, r)?;
    std::fs::write(path, out.into_inner())?;
    set(
        h,
        33,
        "朋友包已导出，请私发 ZIP，让朋友解压后双击 LocalPlay-Join.exe。",
    );
    Ok(())
}
fn bundled() -> Result<Option<Room>, &'static str> {
    let exe = std::env::current_exe().map_err(|_| "无法确定程序路径。")?;
    if !exe
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("LocalPlay-Join.exe"))
    {
        return Ok(None);
    }
    let path = exe.with_file_name("room.lp");
    let err = "请完整解压朋友包，保持 room.lp 与程序在同一个文件夹。";
    if std::fs::metadata(&path).map_err(|_| err)?.len() > 1200 {
        return Err(err);
    }
    Room::parse(&std::fs::read_to_string(path).map_err(|_| err)?)
        .map(Some)
        .ok_or("朋友包配置无效，请让房主重新导出。")
}
#[cfg(test)]
#[test]
fn dpapi_roundtrip() {
    let plain = b"LocalPlay test";
    let blob = protect(plain, true).unwrap();
    assert_ne!(&blob, plain);
    assert_eq!(protect(&blob, false).unwrap(), plain);
}

struct Session {
    room: Room,
    host: bool,
    started: bool,
    guide: Option<std::process::Child>,
}
unsafe fn start(h: HWND, host: bool, preset: Option<Room>) -> Option<Session> {
    let (r, slot) = if let Some(r) = preset {
        let slot = if host { 1 } else { r.guest_slot(rand()) };
        (r, slot)
    } else if host {
        let g = SendMessageW(GetDlgItem(h, 10), CB_GETCURSEL, 0, 0) as usize;
        let node = get(h, 12);
        let node = node.trim().trim_start_matches("tcp://");
        let port = get(h, 11);
        let code = format!(
            "LP1|{g}|{}|{node}|{:016x}|{:032x}",
            port.trim(),
            rand() as u64,
            rand()
        );
        let Some(r) = Room::parse(&code) else {
            msg(
                h,
                "请检查游戏端口和节点地址。节点格式为 域名:端口，星露谷使用 24642。",
            );
            return None;
        };
        (r, 1)
    } else {
        if get(h, 13).trim().is_empty() {
            SendMessageW(GetDlgItem(h, 13), WM_PASTE, 0, 0);
        }
        let Some(r) = Room::parse(&get(h, 13)) else {
            msg(h, "请粘贴房主发来的完整 LP1 邀请码。");
            return None;
        };
        if r.node != DEFAULT_NODE
            && r.node != saved_node()
            && MessageBoxW(
                h,
                w(format!(
                    "房主指定了共享节点 {}。确认信任房主和该节点并连接？",
                    r.node
                ))
                .as_ptr(),
                w("自定义节点").as_ptr(),
                MB_YESNO | MB_DEFBUTTON2,
            ) != IDYES
        {
            return None;
        }
        {
            let slot = r.guest_slot(rand());
            (r, slot)
        }
    };
    let exe = std::env::current_exe().ok()?;
    let Ok(cipher) = protect(r.code().as_bytes(), true) else {
        msg(h, "无法使用 Windows 账户保护组网配置。");
        return None;
    };
    let params = format!(
        "worker {} {} {} {}",
        h as usize,
        std::process::id(),
        slot,
        hex(&cipher)
    );
    if ShellExecuteW(
        h,
        w("runas").as_ptr(),
        w(exe).as_ptr(),
        w(params).as_ptr(),
        null(),
        SW_HIDE,
    ) as usize
        <= 32
    {
        msg(h, "未能启动 EasyTier。创建虚拟网卡需要允许管理员请求。");
        return None;
    }
    for id in [
        10, 11, 12, 13, 20, 21, 25, 26, 28, 41, 42, 43, 44, 45, 46, 48,
    ] {
        EnableWindow(GetDlgItem(h, id), 0);
    }
    if host && save_node(&r.node).is_err() {
        msg(h, "节点仅本次生效，未能写入本地配置。")
    }
    SendMessageW(GetDlgItem(h, 10), CB_SETCURSEL, r.game, 0);
    set(h, 11, &r.port.to_string());
    set(h, 12, &r.node);
    if host && r.fixed.is_none() {
        set(h, 13, &r.code())
    } else {
        set(h, 13, "")
    }
    EnableWindow(GetDlgItem(h, 47), host as i32);
    if host && r.fixed.is_some() {
        EnableWindow(GetDlgItem(h, 44), 1);
        set(h, 54, "下一份包的朋友 IP");
    }
    set(h, 49, &format!("本机 {} /{}", r.ip(slot), r.prefix()));
    set(h, 30, "正在启动 EasyTier 虚拟网卡…");
    set(
        h,
        31,
        &format!(
            "{}   ·   房主 {}   ·   端口 {}\r\n{}",
            GAMES[r.game].0,
            r.ip(1),
            r.port,
            if host {
                GAMES[r.game].3
            } else {
                GAMES[r.game].4
            }
        ),
    );
    set(
        h,
        22,
        if host && r.fixed.is_some() {
            "导出朋友包"
        } else if host {
            "复制邀请码"
        } else {
            "复制入服内容"
        },
    );
    if host {
        set(h, 23, "启动游戏");
        set(h, 34, "房主请在游戏中开服，只有加入方会运行菜单脚本。")
    }
    set(h, 32, &r.paste());
    Some(Session {
        room: r,
        host,
        started: false,
        guide: None,
    })
}

impl Session {
    fn stop(&mut self) {
        if let Some(mut child) = self.guide.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop()
    }
}
unsafe fn launch(h: HWND, s: &mut Session) {
    s.stop();
    let Some(uri) = s.room.steam(s.host) else {
        return;
    };
    if ShellExecuteW(
        h,
        w("open").as_ptr(),
        w(uri).as_ptr(),
        null(),
        null(),
        SW_SHOWNORMAL,
    ) as usize
        <= 32
    {
        msg(h, "无法唤起 Steam，请手动启动游戏。");
        return;
    }
    if s.host {
        return;
    }
    if SendMessageW(GetDlgItem(h, 28), BM_GETCHECK, 0, 0) != 1 {
        set(h, 34, "自动菜单已关闭。请使用上方提示进入游戏。");
        return;
    }
    let Some(sys) = std::env::var_os("SystemRoot") else {
        return;
    };
    // Script text is compiled into the program. No invite data or IP enters PowerShell.
    let ps = PathBuf::from(sys).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    match Command::new(ps)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("../scripts/Connect.ps1").trim_start_matches('\u{feff}'),
        ])
        .env("LP_GAME", s.room.game.to_string())
        .creation_flags(HIDE)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => {
            s.guide = Some(child);
            set(
                h,
                34,
                "等待游戏前台菜单（最多 3 分钟），识别成功后自动打开连接入口。",
            );
            EnableWindow(GetDlgItem(h, 27), 1);
        }
        Err(_) => set(h, 34, "无法运行菜单脚本，请按上方提示手动连接。"),
    }
}
unsafe fn put(h: HWND, s: &Session) {
    if s.host && s.room.fixed.is_some() {
        set(
            h,
            33,
            "自定义网络已启动，请导出朋友包。密码不会复制到剪贴板。",
        );
        return;
    }
    let value = if s.host {
        s.room.code()
    } else {
        s.room.paste()
    };
    set(
        h,
        33,
        if !copy(h, &value) {
            "剪贴板正忙，请重试复制。"
        } else if s.host {
            "邀请码已复制，私发给朋友。"
        } else {
            "入服内容已复制，请在游戏里粘贴。"
        },
    );
}
unsafe extern "system" fn proc(h: HWND, m: u32, a: usize, b: isize) -> isize {
    match m {
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_COMMAND => {
            PostMessageW(h, WM_APP + 1, a, b);
            0
        }
        WM_CTLCOLORSTATIC => {
            SetTextColor(a as _, 0x49321c);
            SetBkColor(a as _, 0xffffff);
            GetStockObject(WHITE_BRUSH) as _
        }
        _ => DefWindowProcW(h, m, a, b),
    }
}
unsafe fn ui() {
    let inst = GetModuleHandleW(null());
    let class = w("LocalPlayWindow");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: inst,
        lpszClassName: class.as_ptr(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: GetStockObject(WHITE_BRUSH) as _,
        ..zeroed()
    };
    RegisterClassW(&wc);
    let h = CreateWindowExW(
        0,
        class.as_ptr(),
        w("LocalPlay    /    EasyTier   ·   0.3").as_ptr(),
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        938,
        626,
        null_mut(),
        null_mut(),
        inst,
        null(),
    );
    if h.is_null() {
        return;
    }
    let font = |size: i32, weight| {
        CreateFontW(
            -size,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            w("Microsoft YaHei UI").as_ptr(),
        )
    };
    let regular = font(15, 400);
    let title = font(23, 700);
    let bold = font(16, 700);
    let add = |id, kind: &str, label: &str, x, y, width, height, flags: u32, f| {
        let style = WS_CHILD | WS_VISIBLE | flags | if kind == "STATIC" { 0 } else { WS_TABSTOP };
        let ctl = CreateWindowExW(
            if kind == "EDIT" { WS_EX_CLIENTEDGE } else { 0 },
            w(kind).as_ptr(),
            w(label).as_ptr(),
            style,
            x,
            y,
            width,
            height,
            h,
            id as _,
            inst,
            null(),
        );
        SendMessageW(ctl, WM_SETFONT, f as _, 1);
        ctl
    };
    let label =
        |id, s: &str, x, y, width, height, f| add(id, "STATIC", s, x, y, width, height, 0, f);
    let button = |id, s: &str, x, y, width| add(id, "BUTTON", s, x, y, width, 36, 0, regular);
    let edit = |id, s: &str, x, y, width| {
        add(
            id,
            "EDIT",
            s,
            x,
            y,
            width,
            30,
            ES_AUTOHSCROLL as u32,
            regular,
        )
    };
    label(1, "LocalPlay   /   和朋友一起玩", 24, 16, 540, 36, title);
    label(
        2,
        "仅与信任的朋友组网。游戏期间保持窗口打开，退出即断开。",
        24,
        56,
        540,
        24,
        regular,
    );
    label(3, "加入朋友的房间", 24, 96, 214, 24, bold);
    let auto = add(
        28,
        "BUTTON",
        "自动打开连接入口（本机识别）",
        286,
        92,
        269,
        28,
        BS_AUTOCHECKBOX as u32,
        regular,
    );
    SendMessageW(auto, BM_SETCHECK, 1, 0);
    edit(13, "", 24, 128, 365);
    button(21, "连接并启动游戏", 399, 125, 156);
    label(4, "两种模式共用 · 游戏", 24, 186, 180, 25, bold);
    label(5, "游戏端口", 245, 186, 95, 25, regular);
    label(6, "共享节点（地址及端口）", 344, 186, 220, 25, regular);
    let combo = add(
        10,
        "COMBOBOX",
        "",
        24,
        217,
        209,
        220,
        CBS_DROPDOWNLIST as _,
        regular,
    );
    for g in &GAMES {
        SendMessageW(combo, CB_ADDSTRING, 0, w(g.0).as_ptr() as _);
    }
    SendMessageW(combo, CB_SETCURSEL, 0, 0);
    edit(11, "10999", 245, 216, 88);
    edit(12, &saved_node(), 344, 216, 211);
    button(20, "快捷联机 · 随机开房", 24, 259, 309);
    button(25, "保存节点", 344, 259, 100);
    button(26, "恢复默认", 454, 259, 101);
    label(
        30,
        "等待操作   ·   复制邀请码后点击加入，游戏与端口自动填好。",
        24,
        319,
        540,
        48,
        bold,
    );
    label(31,"首次组网时，Windows 会请求管理员权限。\r\n房主仍需在游戏中开服。工具不会修改存档或防火墙。",24,368,538,52,regular);
    let result = edit(32, "", 24, 423, 531);
    SendMessageW(result, 0x00CF, 1, 0);
    button(22, "复制", 24, 466, 145);
    button(23, "重新启动连接", 179, 466, 119);
    button(27, "停止脚本", 305, 466, 98);
    EnableWindow(GetDlgItem(h, 27), 0);
    label(
        34,
        "加入时使用本机文字识别辅助打开游戏菜单，可随时停止。",
        24,
        538,
        538,
        40,
        regular,
    );
    label(40, "自定义网络", 586, 16, 320, 36, title);
    label(
        50,
        "共用左侧游戏、端口和节点，固定 /24。",
        586,
        56,
        322,
        25,
        regular,
    );
    label(51, "网络名称", 586, 96, 300, 24, bold);
    edit(41, "", 586, 128, 301);
    label(52, "网络密码", 586, 170, 301, 23, bold);
    let pass = add(
        42,
        "EDIT",
        "",
        586,
        197,
        301,
        30,
        (ES_PASSWORD | ES_AUTOHSCROLL) as u32,
        regular,
    );
    SendMessageW(pass, 0x00c5, 256, 0);
    SendMessageW(GetDlgItem(h, 41), 0x00c5, 128, 0);
    label(53, "房主虚拟 IP", 586, 242, 149, 26, regular);
    label(54, "朋友 IP（空为随机）", 742, 242, 164, 26, regular);
    edit(43, "10.126.126.1", 586, 272, 144);
    edit(44, "", 742, 272, 145);
    button(45, "保存配置", 586, 317, 141);
    button(48, "载入配置", 741, 317, 146);
    button(46, "自定义联机 · 保存并开房", 586, 366, 301);
    button(47, "导出朋友包 ZIP", 586, 416, 301);
    label(
        55,
        "包含网络密码，仅私发给信任的人。\r\n朋友解压后双击 LocalPlay-Join.exe。",
        586,
        466,
        323,
        59,
        regular,
    );
    label(
        49,
        "固定朋友 IP 时，每人应使用不同地址。",
        586,
        538,
        322,
        40,
        regular,
    );
    let packaged = match bundled() {
        Ok(v) => v,
        Err(e) => {
            msg(h, e);
            return;
        }
    };
    let load_profile = || {
        pref()
            .ok()
            .and_then(|p| std::fs::read(p.with_file_name("custom.dat")).ok())
            .and_then(|b| unseal(&b))
    };
    if packaged.is_none() {
        if let Some(r) = load_profile() {
            restore(h, &r);
            set(h, 30, "已载入自定义网络。请点击右侧「保存并开房」。")
        }
    }
    SetTimer(h, 1, 600, None);
    button(24, "退出并断开", 410, 466, 145);
    for id in [22, 23] {
        EnableWindow(GetDlgItem(h, id), 0);
    }
    label(33, "", 24, 509, 533, 24, regular);
    let mut m: MSG = zeroed();
    let mut session: Option<Session> = None;
    if let Some(r) = packaged {
        set(h, 1, &format!("LocalPlay   /   {}", GAMES[r.game].0));
        set(
            h,
            2,
            "已读取朋友包。请允许 Windows 网卡权限，游戏时保持此窗口打开。",
        );
        set(h, 30, "正在加入朋友的网络…");
        set(h, 49, &format!("共享节点   {}", r.node));
        for id in [
            3, 4, 5, 6, 10, 11, 12, 13, 20, 21, 25, 26, 40, 41, 42, 43, 44, 45, 46, 47, 48, 50, 51,
            52, 53, 54, 55,
        ] {
            ShowWindow(GetDlgItem(h, id), SW_HIDE);
        }
        SetWindowPos(h, null_mut(), 0, 0, 602, 463, SWP_NOMOVE | SWP_NOZORDER);
        for (id, x, y, width, height) in [
            (49, 24, 88, 532, 23),
            (28, 24, 116, 528, 28),
            (30, 24, 155, 531, 43),
            (31, 24, 203, 535, 52),
            (32, 24, 257, 531, 30),
            (22, 24, 300, 145, 36),
            (23, 179, 300, 119, 36),
            (27, 305, 300, 98, 36),
            (24, 410, 300, 145, 36),
            (33, 24, 345, 538, 25),
            (34, 24, 375, 538, 40),
        ] {
            MoveWindow(GetDlgItem(h, id), x, y, width, height, 1);
        }
        ShowWindow(h, SW_SHOWNORMAL);
        UpdateWindow(h);
        session = start(h, false, Some(r));
        if session.is_none() {
            return;
        }
        EnableWindow(GetDlgItem(h, 28), 1);
        SetFocus(GetDlgItem(h, 28));
    } else {
        ShowWindow(h, SW_SHOWNORMAL);
        SetFocus(GetDlgItem(h, 13));
        SendMessageW(GetDlgItem(h, 13), 0x00c5, 256, 0);
    }
    while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
        if m.hwnd == h && m.message == WM_APP + 1 {
            let id = m.wParam & 65535;
            match id {
                10 if (m.wParam >> 16) == CBN_SELCHANGE as usize && session.is_none() => {
                    let idx = SendMessageW(combo, CB_GETCURSEL, 0, 0) as usize;
                    if let Some(game) = GAMES.get(idx) {
                        set(h, 11, &game.1.to_string());
                    }
                }
                20 | 21 if session.is_none() => {
                    session = start(h, id == 20, None);
                }
                45 | 46 if session.is_none() => {
                    if let Some(r) = fields(h) {
                        match save_profile(&r) {
                            Ok(()) => {
                                set(h, 33, "已用当前 Windows 账户加密保存自定义配置。");
                                if id == 46 {
                                    session = start(h, true, Some(r));
                                }
                            }
                            Err(e) => msg(h, &format!("保存失败：{e}")),
                        }
                    }
                }
                48 if session.is_none() => {
                    if let Some(r) = load_profile() {
                        restore(h, &r);
                        set(h, 33, "已恢复自定义配置。")
                    } else {
                        msg(h, "没有找到可读取的自定义配置。")
                    }
                }
                28 if session.is_some()
                    && SendMessageW(GetDlgItem(h, 28), BM_GETCHECK, 0, 0) == 0 =>
                {
                    if let Some(s) = session.as_mut() {
                        s.stop();
                        EnableWindow(GetDlgItem(h, 27), 0);
                        set(h, 34, "自动菜单已关闭。");
                    }
                }
                47 => {
                    let room = match session.as_ref() {
                        Some(s) if s.host => Some(s.room.clone()),
                        Some(_) => None,
                        None => fields(h),
                    };
                    if let Some(r) = room {
                        if let Err(e) = export(h, &r) {
                            msg(h, &format!("导出失败：{e}"))
                        }
                    }
                }
                22 | 23 => {
                    if let Some(s) = session.as_mut() {
                        if id == 22 && s.host && s.room.fixed.is_some() {
                            if let Err(e) = export(h, &s.room) {
                                msg(h, &format!("导出失败：{e}"))
                            }
                        } else if id == 22 {
                            put(h, s)
                        } else {
                            launch(h, s)
                        }
                    }
                }
                25 | 26 if session.is_none() => {
                    let val = if id == 26 {
                        DEFAULT_NODE.to_string()
                    } else {
                        get(h, 12).trim().to_string()
                    };
                    match save_node(&val) {
                        Ok(()) => {
                            set(h, 12, &val);
                            set(h, 33, "节点已保存，下次开房自动使用。")
                        }
                        Err(e) => msg(h, &format!("无法保存节点：{e}")),
                    }
                }
                27 => {
                    if let Some(s) = session.as_mut() {
                        s.stop();
                        EnableWindow(GetDlgItem(h, 27), 0);
                        set(h, 34, "菜单脚本已停止，组网保持连接。")
                    }
                }
                24 => {
                    DestroyWindow(h);
                }
                _ => {}
            }
            continue;
        }
        if m.hwnd == h && m.message == WM_TIMER {
            if let Some(s) = session.as_mut() {
                if let Some(status) = s.guide.as_mut().and_then(|c| c.try_wait().ok().flatten()) {
                    s.guide = None;
                    EnableWindow(GetDlgItem(h, 27), 0);
                    set(
                        h,
                        34,
                        if status.success() {
                            "已发送菜单操作。请确认窗口，按需粘贴并回车。"
                        } else {
                            "未识别到菜单或系统不支持 OCR，请按上方提示手动连接。"
                        },
                    );
                }
            }
            continue;
        }
        if m.hwnd == h && m.message == STATUS {
            if let Some(s) = session.as_mut() {
                if m.wParam != 2 && s.guide.is_some() {
                    s.stop();
                    EnableWindow(GetDlgItem(h, 27), 0);
                    set(h, 34, "房主连接中断，脚本已停止。恢复后可点重新启动连接。")
                }
                let ready = m.wParam == 2 || m.wParam == 1 && s.host;
                let text = match m.wParam {
                    4 => "配置解密失败。请使用同一个 Windows 账户授权并重试。",
                    3 => "网络进程已停止。请退出后重试，并检查网卡权限或安全软件。",
                    0 if m.lParam > 12 => "网卡未就绪，请退出后重试，检查是否有 VPN 地址冲突。",
                    0 => "正在启动虚拟网卡…",
                    2 if s.host => "已发现队友   ·   请在游戏中开放房间",
                    2 => "已发现房主   ·   请按下方提示进入游戏",
                    _ if m.lParam > 25 => {
                        "仍在等待对方。若双方均在线，请检查共享节点或换节点重开。"
                    }
                    _ if s.host => "网卡已启动   ·   等待朋友加入",
                    _ => "网卡已启动   ·   正在寻找房主…",
                };
                set(h, 30, text);
                if ready && !s.started {
                    s.started = true;
                    put(h, s);
                    launch(h, s);
                }
                for id in [22, 23] {
                    EnableWindow(GetDlgItem(h, id), (m.wParam == 1 || m.wParam == 2) as i32);
                }
            }
            continue;
        }
        if IsDialogMessageW(h, &m) == 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}
pub fn run() {
    unsafe {
        let a: Vec<_> = std::env::args().collect();
        if a.len() == 1 {
            ui()
        } else if a.len() == 6 && a[1] == "worker" {
            if let (Ok(hwnd), Ok(pid), Ok(slot)) =
                (a[2].parse::<usize>(), a[3].parse(), a[4].parse())
            {
                let Some(room) = decode(&a[5]).and_then(|b| unseal(&b)) else {
                    PostMessageW(hwnd as HWND, STATUS, 4, 0);
                    return;
                };
                let _ = worker(hwnd as HWND, pid, room, slot);
                PostMessageW(hwnd as HWND, STATUS, 3, 0);
            }
        }
    }
}
