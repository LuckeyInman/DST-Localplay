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
fn extract_runtime(dir: &Temp) -> std::io::Result<()> {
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

    Ok(())
}
fn check_runtime() -> std::io::Result<()> {
    let path = std::env::temp_dir().join(format!("LocalPlay-test-{:032x}", rand()));
    std::fs::create_dir(&path)?;
    let dir = Temp(path);
    extract_runtime(&dir)?;
    for name in ["easytier-core.exe", "easytier-cli.exe"] {
        let output = command(&dir, name)
            .arg("--version")
            .stdout(Stdio::piped())
            .output()?;
        if !output.status.success() || !String::from_utf8_lossy(&output.stdout).contains("2.7.2") {
            return Err(std::io::Error::other("EasyTier runtime check failed"));
        }
    }
    Ok(())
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
    extract_runtime(&dir)?;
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
unsafe fn copy(h: HWND, s: &str) -> u32 {
    let v = w(s);
    if OpenClipboard(h) == 0 {
        return 0;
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
    let seq = if ok { GetClipboardSequenceNumber() } else { 0 };
    CloseClipboard();
    seq
}
unsafe fn set(h: HWND, id: i32, s: &str) {
    let ctl = GetDlgItem(h, id);
    if !ctl.is_null() {
        SetWindowTextW(ctl, w(s).as_ptr());
        InvalidateRect(ctl, null(), 0);
    }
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
    let data = protect(r.serialize().as_bytes(), true)?;
    let tmp = path.with_extension(format!("{:032x}.tmp", rand()));
    std::fs::write(&tmp, data)?;
    std::fs::rename(tmp, path)
}
unsafe fn export(h: HWND, r: &Room) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut profile = r.clone();
    if r.fixed.guest.is_some() || IsWindowVisible(GetDlgItem(h, 44)) != 0 {
        profile = Room::custom(
            r.game,
            r.port,
            &r.node,
            &r.id,
            &r.key,
            &r.ip(1),
            get(h, 44).trim(),
        )
        .map_err(std::io::Error::other)?;
    }
    let r = &profile;
    let mut file = [0u16; 1024];
    let suffix = r
        .fixed
        .guest
        .map(|addr| format!("-{addr}"))
        .unwrap_or_default();
    let name = w(format!("LocalPlay-{}-Join{suffix}.exe", GAMES[r.game].0));
    file[..name.len()].copy_from_slice(&name);
    let filter = w("LocalPlay (*.exe)\0*.exe\0");
    let ext = w("exe");
    let title = w("导出朋友版 EXE · 内含网络密码，仅私发给信任的朋友");
    let mut dlg = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: h,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrDefExt: ext.as_ptr(),
        lpstrTitle: title.as_ptr(),
        Flags: OFN_OVERWRITEPROMPT
            | OFN_NOTESTFILECREATE
            | OFN_SHAREAWARE
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR,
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
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        return Err(std::io::Error::other("请使用 .exe 后缀"));
    }
    let saved = portable::write_guest(&path, r)?;
    if saved != path {
        msg(
            h,
            &format!(
                "原文件被占用或无法覆盖。朋友版已另存为：\r\n{}",
                saved.display()
            ),
        );
    }
    set(h, 33, "已导出朋友版 EXE，仅私发给信任的朋友。");
    Ok(())
}
#[path = "portable.rs"]
mod portable;
use portable::bundled;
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
    ready: bool,
    guide: Option<std::process::Child>,
}
unsafe fn start(h: HWND, host: bool, r: Room) -> Option<Session> {
    let slot = if host { 1 } else { r.guest_slot(rand()) };
    let exe = std::env::current_exe().ok()?;
    let Ok(cipher) = protect(r.serialize().as_bytes(), true) else {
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
    set(h, 30, "正在建立连接");
    set(
        h,
        31,
        if host {
            GAMES[r.game].3
        } else {
            GAMES[r.game].4
        },
    );
    set(
        h,
        32,
        &format!("{}    ·    房主 {}:{}", GAMES[r.game].0, r.ip(1), r.port),
    );
    set(
        h,
        34,
        if host {
            "保持窗口开启，退出后断开连接。"
        } else {
            "找到房主后点击「加入游戏」。"
        },
    );
    set(h, 38, &format!("我的虚拟 IP    {}", r.ip(slot)));
    Some(Session {
        room: r,
        host,
        started: false,
        ready: false,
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
unsafe fn launch(h: HWND, s: &mut Session, seq: u32) {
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
        set(h, 34, "自动入服已关闭。请使用上方提示进入游戏。");
        return;
    }
    if seq == 0 {
        set(h, 34, "未复制入服内容，已暂停辅助。");
        return;
    }
    let Some(sys) = std::env::var_os("SystemRoot") else {
        return;
    };
    // Script text is compiled into the program. No network credentials or IP enters PowerShell.
    let ps = PathBuf::from(sys).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    match Command::new(ps)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("../scripts/Connect.ps1").trim_start_matches('\u{feff}'),
        ])
        .env("LP_GAME", s.room.game.to_string())
        .env("LP_SEQ", seq.to_string())
        .env("LP_PORT", s.room.port.to_string())
        .creation_flags(HIDE)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => {
            s.guide = Some(child);
            set(h, 34, "请保持游戏在前台，3 分钟内尝试切英文并入服。");
            EnableWindow(GetDlgItem(h, 27), 1);
        }
        Err(_) => set(h, 34, "无法运行菜单脚本，请按上方提示手动连接。"),
    }
}
unsafe fn put(h: HWND, s: &Session) -> u32 {
    if s.host {
        return 0;
    }
    let seq = copy(h, &s.room.paste());
    set(
        h,
        33,
        if seq != 0 {
            "已复制入服内容，可在游戏中粘贴。"
        } else {
            "剪贴板正忙，请重试。"
        },
    );
    seq
}
#[path = "window.rs"]
mod window;
pub fn run() {
    unsafe {
        let a: Vec<_> = std::env::args().collect();
        if a.len() == 2 && a[1] == "--check-export" {
            std::process::exit(if portable::check_export().is_ok() {
                0
            } else {
                1
            });
        }
        if a.len() == 2 && a[1] == "--check-embedded" {
            std::process::exit(
                if bundled().ok().flatten() == Some(portable::example()) && check_runtime().is_ok()
                {
                    0
                } else {
                    1
                },
            );
        }
        if a.len() == 2 && a[1] == "--check-runtime" {
            std::process::exit(if check_runtime().is_ok() { 0 } else { 1 });
        }
        if a.len() == 1 {
            window::ui()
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
