//! Native Windows views. Only the active page participates in keyboard navigation.
use super::*;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED};
const WHITE: u32 = 0xffffff;
const INK: u32 = 0x30251f;
const MUTED: u32 = 0x806f64;
const BLUE: u32 = 0xdb524c;
const PALE: u32 = 0xfff1ef;
const LINE: u32 = 0xeee7e3;
const HOME: &[i32] = &[10, 14, 15, 16, 17, 18, 19, 20, 47];
const SETTINGS: &[i32] = &[
    11, 12, 41, 42, 43, 44, 45, 46, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59,
];
const LIVE: &[i32] = &[30, 31, 32, 34, 22, 23, 24, 27, 28, 35, 37, 38];
const PICK: &[i32] = &[60, 61, 62, 63, 64, 65, 66];
const COMMAND: u32 = WM_APP + 6;
const W: i32 = 480;
const H: i32 = 522;
fn typeface() -> &'static str {
    static FACE: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    FACE.get_or_init(|| unsafe {
        let dc = GetDC(null_mut());
        let face = w("Microsoft YaHei UI");
        let f = CreateFontW(-16, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
        let old = SelectObject(dc, f);
        let mut name = [0u16; 80];
        GetTextFaceW(dc, 80, name.as_mut_ptr());
        SelectObject(dc, old);
        DeleteObject(f);
        ReleaseDC(null_mut(), dc);
        if name.starts_with(&face) {
            "Microsoft YaHei UI"
        } else {
            "Noto Sans CJK SC"
        }
    })
}
fn font(px: i32, bold: bool) -> HFONT {
    unsafe {
        CreateFontW(
            -px,
            0,
            0,
            0,
            if bold { 700 } else { 400 },
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            w(typeface()).as_ptr(),
        )
    }
}
unsafe fn text(
    dc: HDC,
    s: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    size: i32,
    col: u32,
    bold: bool,
    center: bool,
) {
    let f = font(size, bold);
    let old = SelectObject(dc, f);
    SetTextColor(dc, col);
    SetBkMode(dc, TRANSPARENT as i32);
    let mut r = RECT {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    };
    DrawTextW(
        dc,
        w(s).as_ptr(),
        -1,
        &mut r,
        DT_SINGLELINE
            | DT_END_ELLIPSIS
            | DT_VCENTER
            | DT_NOPREFIX
            | if center { DT_CENTER } else { 0 },
    );
    SelectObject(dc, old);
    DeleteObject(f);
}
unsafe fn panel(dc: HDC, x: i32, y: i32, width: i32, height: i32, r: i32, bg: u32, border: u32) {
    let b = CreateSolidBrush(bg);
    let p = CreatePen(PS_SOLID, 1, border);
    let ob = SelectObject(dc, b);
    let op = SelectObject(dc, p);
    RoundRect(dc, x, y, x + width, y + height, r, r);
    SelectObject(dc, ob);
    SelectObject(dc, op);
    DeleteObject(p);
    DeleteObject(b);
}
unsafe fn stroke(dc: HDC, points: &[(i32, i32)], thickness: i32, color: u32) {
    let p = CreatePen(PS_SOLID, thickness, color);
    let old = SelectObject(dc, p);
    MoveToEx(dc, points[0].0, points[0].1, null_mut());
    for (x, y) in &points[1..] {
        LineTo(dc, *x, *y);
    }
    SelectObject(dc, old);
    DeleteObject(p);
}
unsafe fn game_icon(dc: HDC, g: usize) {
    let patterns = [
        [
            "    r    ",
            "   rr  r ",
            "  rrr rr ",
            " rrrrrrr ",
            " rrroorr ",
            " rrooorr ",
            "  ooooo  ",
            " k     k ",
            "  kkkkk  ",
        ],
        [
            "      gg ",
            "  g  ggg ",
            " ggg gg  ",
            "  ggg    ",
            "    g    ",
            "  ooooo  ",
            " ooooooo ",
            "  ooooo  ",
            "    o    ",
        ],
        [
            "      bb ",
            "     bbb ",
            "    bbb  ",
            " b bbb   ",
            "  bbb    ",
            "   bb    ",
            "  k  b   ",
            " k       ",
            "         ",
        ],
        [
            "    b    ",
            "   bbb   ",
            "   b b   ",
            "  b   b  ",
            "  b g b  ",
            " b ggg b ",
            " b     b ",
            "bb orr bb",
            "         ",
        ],
        [
            "   bbb   ",
            "   bbb   ",
            "    b    ",
            "    b    ",
            " bbbbbbb ",
            " b     b ",
            " b     b ",
            "ggg   ooo",
            "ggg   ooo",
        ],
    ];
    for (y, line) in patterns[g].iter().enumerate() {
        for (x, c) in line.bytes().enumerate() {
            let color = match c {
                b'b' => BLUE,
                b'g' => 0x70992c,
                b'r' => 0x3957ef,
                b'o' => 0x26acf9,
                b'k' => INK,
                _ => continue,
            };
            panel(
                dc,
                27 + x as i32 * 3,
                22 + y as i32 * 3,
                3,
                3,
                0,
                color,
                color,
            );
        }
    }
}
unsafe fn draw(h: HWND, d: &DRAWITEMSTRUCT) {
    let dc = d.hDC;
    let id = d.CtlID as i32;
    let width = d.rcItem.right;
    let ht = d.rcItem.bottom;
    let s = get(h, id);
    let state = GetWindowLongPtrW(h, GWLP_USERDATA);
    let custom = state & 1 != 0;
    let game = (state >> 1) as usize;
    let pressed = d.itemState & ODS_SELECTED != 0;
    let disabled = d.itemState & ODS_DISABLED != 0;
    let hot = GetWindowLongPtrW(d.hwndItem, GWLP_USERDATA) == 1;
    FillRect(dc, &d.rcItem, GetStockObject(WHITE_BRUSH) as _);
    let accent = if pressed {
        0xa83a32
    } else if hot {
        0xee635b
    } else {
        BLUE
    };
    match id {
        1 => {
            panel(dc, 0, 3, 36, 36, 17, BLUE, BLUE);
            stroke(dc, &[(9, 23), (18, 12), (27, 23)], 2, WHITE);
            for (x, y) in [(9, 23), (18, 12), (27, 23)] {
                panel(dc, x - 3, y - 3, 7, 7, 7, WHITE, WHITE)
            }
            text(dc, "LocalPlay", 47, 0, 155, ht, 23, INK, true, false);
        }
        2 => {
            let active = s == "已连接";
            let c = if active { 0x618805 } else { MUTED };
            let bg = if active { 0xeafaee } else { 0xfaf7f6 };
            panel(dc, 0, 0, width, ht, ht, bg, bg);
            panel(dc, 12, 11, 7, 7, 7, c, c);
            text(dc, &s, 25, 0, width - 26, ht, 13, c, true, false)
        }
        60..=64 => {
            let i = (id - 60) as usize;
            let selected = i == game;
            panel(
                dc,
                0,
                0,
                width,
                ht,
                18,
                if hot || selected { PALE } else { WHITE },
                if selected { BLUE } else { LINE },
            );
            let state = SaveDC(dc);
            SetViewportOrgEx(dc, -5, -5, null_mut());
            game_icon(dc, i);
            RestoreDC(dc, state);
            text(dc, &s, 66, 0, width - 153, ht, 16, INK, true, false);
            if selected {
                stroke(
                    dc,
                    &[(width - 39, 30), (width - 33, 36), (width - 22, 24)],
                    3,
                    BLUE,
                );
            }
        }
        10 => {
            panel(
                dc,
                0,
                0,
                width,
                ht,
                22,
                if hot { PALE } else { WHITE },
                if hot { BLUE } else { LINE },
            );
            panel(dc, 14, 10, 52, 52, 16, 0xf8f5f4, 0xf8f5f4);
            game_icon(dc, game);
            text(
                dc,
                GAMES[game].0,
                80,
                9,
                width - 120,
                29,
                18,
                INK,
                true,
                false,
            );
            text(dc, &s, 80, 36, width - 120, 25, 13, MUTED, false, false);
            stroke(
                dc,
                &[(width - 34, 33), (width - 28, 39), (width - 22, 33)],
                2,
                MUTED,
            );
        }
        16 | 17 => {
            let checked = custom == (id == 17);
            let bg = if checked { PALE } else { WHITE };
            panel(
                dc,
                0,
                0,
                width,
                ht,
                22,
                bg,
                if checked || hot { accent } else { LINE },
            );
            let c = if checked { BLUE } else { INK };
            text(dc, &s, 16, 10, width - 52, 26, 16, c, true, false);
            text(
                dc,
                if id == 16 {
                    "每次开房自动分配"
                } else {
                    "保存并复用网络"
                },
                16,
                38,
                width - 20,
                22,
                13,
                MUTED,
                false,
                false,
            );
            panel(
                dc,
                width - 33,
                15,
                17,
                17,
                17,
                WHITE,
                if checked { BLUE } else { 0xdad2cf },
            );
            if checked {
                panel(dc, width - 29, 19, 9, 9, 9, BLUE, BLUE);
            }
        }
        18 => {
            panel(
                dc,
                0,
                0,
                width,
                ht,
                16,
                if hot { PALE } else { 0xfcfafa },
                if hot { PALE } else { 0xfcfafa },
            );
            text(dc, "网络设置", 16, 0, 90, ht, 15, INK, true, false);
            text(dc, &s, 114, 0, width - 160, ht, 14, MUTED, false, false);
            stroke(
                dc,
                &[(width - 26, 19), (width - 21, 24), (width - 26, 29)],
                2,
                MUTED,
            );
        }
        14 | 15 | 50..=55 | 58 => text(dc, &s, 0, 0, width, ht, 14, MUTED, true, false),
        19 | 33 | 34 | 59 => text(
            dc,
            &s,
            0,
            0,
            width,
            ht,
            13,
            if id == 33 { BLUE } else { MUTED },
            false,
            true,
        ),
        56 | 65 => text(dc, &s, 0, 0, width, ht, 21, INK, true, false),
        30 => text(dc, &s, 0, 0, width, ht, 23, INK, true, true),
        31 => text(dc, &s, 0, 0, width, ht, 14, MUTED, false, true),
        38 => text(dc, &s, 0, 0, width, ht, 15, INK, true, true),
        32 => text(dc, &s, 0, 0, width, ht, 15, BLUE, true, true),
        35 => {
            panel(dc, 0, 0, width, ht, ht, PALE, PALE);
            stroke(dc, &[(17, 43), (36, 21), (55, 43)], 3, BLUE);
            for (x, y) in [(17, 43), (36, 21), (55, 43)] {
                panel(dc, x - 6, y - 6, 13, 13, 13, BLUE, BLUE)
            }
        }
        24 | 27 | 37 | 57 | 66 | 71 => text(
            dc,
            &s,
            0,
            0,
            width,
            ht,
            14,
            if disabled {
                0xc2b7b0
            } else if hot {
                BLUE
            } else {
                MUTED
            },
            false,
            true,
        ),
        _ => {
            let primary = matches!(id, 20 | 45 | 22);
            let bg = if disabled {
                LINE
            } else if primary {
                accent
            } else if hot {
                PALE
            } else {
                WHITE
            };
            panel(dc, 0, 0, width, ht, 20, bg, if primary { bg } else { LINE });
            text(
                dc,
                &s,
                0,
                0,
                width,
                ht,
                16,
                if disabled {
                    MUTED
                } else if primary {
                    WHITE
                } else {
                    INK
                },
                true,
                true,
            )
        }
    }
    if d.itemState & ODS_FOCUS != 0 && d.itemState & 0x100 == 0 {
        let focus = RECT {
            left: 5,
            top: 5,
            right: width - 5,
            bottom: ht - 5,
        };
        DrawFocusRect(dc, &focus);
    }
}
const INPUTS: [(i32, i32, i32, i32); 6] = [
    (12, 28, 142, 308),
    (11, 348, 142, 104),
    (41, 28, 225, 424),
    (42, 28, 305, 424),
    (43, 28, 385, 204),
    (44, 248, 385, 204),
];
unsafe extern "system" fn proc(h: HWND, m: u32, a: usize, b: isize) -> isize {
    match m {
        WM_COMMAND => {
            if a >> 16 == 0 {
                PostMessageW(h, COMMAND, a, b);
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_DRAWITEM => {
            draw(h, &*(b as *const DRAWITEMSTRUCT));
            1
        }
        WM_CTLCOLOREDIT => {
            SetTextColor(a as _, INK);
            SetBkColor(a as _, WHITE);
            GetStockObject(WHITE_BRUSH) as _
        }
        WM_CTLCOLORSTATIC => {
            SetTextColor(a as _, MUTED);
            SetBkColor(a as _, WHITE);
            GetStockObject(WHITE_BRUSH) as _
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let dc = BeginPaint(h, &mut ps);
            FillRect(dc, &ps.rcPaint, GetStockObject(WHITE_BRUSH) as _);
            stroke(dc, &[(28, 78), (452, 78)], 1, LINE);
            for (id, x, y, width) in INPUTS {
                let ctl = GetDlgItem(h, id);
                if !ctl.is_null() && IsWindowVisible(ctl) != 0 {
                    panel(
                        dc,
                        x,
                        y,
                        width,
                        42,
                        16,
                        WHITE,
                        if GetFocus() == ctl { BLUE } else { LINE },
                    );
                }
            }
            EndPaint(h, &ps);
            0
        }
        _ => DefWindowProcW(h, m, a, b),
    }
}
#[derive(Copy, Clone, PartialEq)]
enum View {
    Home,
    Pick,
    Setup,
    Host,
    Guest,
}
struct Model {
    game: usize,
    custom: bool,
    view: View,
    session: Option<Session>,
    prepared: Option<Room>,
    saved: Option<Room>,
    backup: Vec<(i32, String)>,
}
impl Model {
    unsafe fn show(&mut self, h: HWND, page: View) {
        self.view = page;
        let height = if page == View::Setup && !self.custom {
            322
        } else {
            H
        };
        let mut outer: RECT = zeroed();
        let mut client: RECT = zeroed();
        GetWindowRect(h, &mut outer);
        GetClientRect(h, &mut client);
        SetWindowPos(
            h,
            null_mut(),
            0,
            0,
            outer.right - outer.left,
            outer.bottom - outer.top - client.bottom + height,
            SWP_NOZORDER | SWP_NOMOVE,
        );
        SetWindowLongPtrW(
            h,
            GWLP_USERDATA,
            ((self.game as isize) << 1) | self.custom as isize,
        );
        for group in [HOME, SETTINGS, LIVE, PICK] {
            for &id in group {
                ShowWindow(GetDlgItem(h, id), SW_HIDE);
            }
        }
        let show = |id| {
            ShowWindow(GetDlgItem(h, id), SW_SHOW);
        };
        set(h, 33, "");
        match page {
            View::Home => {
                for &id in HOME {
                    show(id);
                }
                set(
                    h,
                    20,
                    if self.game == 4 {
                        "开启联机网络"
                    } else {
                        "开房并启动游戏"
                    },
                );
                let port = get(h, 11);
                let sub = if port == "0" {
                    "手动启动".into()
                } else {
                    format!("游戏端口    {port}")
                };
                set(h, 10, &sub);
                set(h, 18, &get(h, if self.custom { 41 } else { 12 }));
                set(
                    h,
                    19,
                    if self.custom {
                        "沿用已保存的网络，朋友版 EXE可重复使用。"
                    } else {
                        "只需私发导出的 EXE，朋友无需输入账号。"
                    },
                );
                set(h, 2, "未连接");
            }
            View::Pick => {
                for &id in PICK {
                    show(id)
                }
                SetFocus(GetDlgItem(h, 60 + self.game as i32));
            }
            View::Setup => {
                self.backup = INPUTS
                    .iter()
                    .map(|&(id, _, _, _)| (id, get(h, id)))
                    .collect();
                let y = if self.custom { 444 } else { 245 };
                MoveWindow(GetDlgItem(h, 45), 28, y, 264, 42, 0);
                MoveWindow(GetDlgItem(h, 46), 304, y, 148, 42, 0);
                MoveWindow(GetDlgItem(h, 59), 10, y + 46, 460, 22, 0);
                for &id in SETTINGS {
                    if (self.custom && id != 58) || (!self.custom && !matches!(id,41..=44|52..=55))
                    {
                        show(id);
                    }
                }
                set(
                    h,
                    56,
                    if self.custom {
                        "自定义网络"
                    } else {
                        "快捷联机设置"
                    },
                );
                set(
                    h,
                    59,
                    if self.custom {
                        "密码由当前 Windows 账户加密保存。"
                    } else {
                        "每次启动使用新的网络名和密码。"
                    },
                );
                set(
                    h,
                    58,
                    if self.custom {
                        ""
                    } else {
                        "支持 TCP、UDP、WS 和 WSS，默认使用 TCP。"
                    },
                );
                SetFocus(GetDlgItem(h, 12));
            }
            View::Host | View::Guest => {
                for id in [30, 31, 32, 34, 35, 22, 23, 24, 38] {
                    show(id);
                }
                let host = page == View::Host;
                if self.game == 4 {
                    ShowWindow(GetDlgItem(h, 23), SW_HIDE);
                    MoveWindow(GetDlgItem(h, 22), 28, 331, 424, 46, 1);
                }

                if host {
                    set(h, 22, "导出朋友版 EXE");
                    set(h, 23, "启动游戏");
                    if self.custom {
                        show(44);
                        show(37);
                        MoveWindow(GetDlgItem(h, 44), 260, 395, 180, 23, 1);
                    }
                } else {
                    set(
                        h,
                        22,
                        if self.game == 4 {
                            "复制房主 IP"
                        } else {
                            "加入游戏"
                        },
                    );
                    EnableWindow(GetDlgItem(h, 22), 0);
                    if self.game != 4 {
                        show(28);
                        show(27);
                    }
                    EnableWindow(GetDlgItem(h, 27), 0);
                }
                set(h, 2, "连接中");
            }
        }
        InvalidateRect(h, null(), 1);
        for id in [10, 16, 17, 18] {
            InvalidateRect(GetDlgItem(h, id), null(), 1);
        }
    }
    unsafe fn restore(&self, h: HWND) {
        if self.custom {
            if let Some(r) = &self.saved {
                set(h, 41, &r.id);
                set(h, 42, &r.key);
                set(h, 43, &r.ip(1));
                set(
                    h,
                    44,
                    &r.fixed.guest.map(|ip| ip.to_string()).unwrap_or_default(),
                );
                set(h, 12, &r.node);
                if r.game == self.game {
                    set(h, 11, &r.port.to_string());
                }
            }
        } else {
            set(h, 12, &saved_node());
        }
    }
    unsafe fn room(&mut self, h: HWND) -> Option<Room> {
        let Ok(port) = get(h, 11).trim().parse::<u16>() else {
            msg(h, "请输入 0 到 65535 之间的端口号。");
            return None;
        };
        let node = get(h, 12);
        let node = node.trim();
        let result = if self.custom {
            Room::custom(
                self.game,
                port,
                node,
                get(h, 41).trim(),
                &get(h, 42),
                get(h, 43).trim(),
                get(h, 44).trim(),
            )
        } else {
            if let Some(room) = &self.prepared {
                if room.game == self.game && room.port == port && room.node == node {
                    return Some(room.clone());
                }
            }
            Room::quick(self.game, port, node, rand(), rand())
        };
        match result {
            Ok(r) => {
                if !self.custom {
                    self.prepared = Some(r.clone())
                }
                Some(r)
            }
            Err(e) => {
                msg(h, e);
                None
            }
        }
    }
    unsafe fn save(&mut self, h: HWND, r: &Room) -> bool {
        let result = if self.custom {
            save_profile(r)
        } else {
            save_node(&r.node)
        };
        if let Err(e) = result {
            msg(h, &format!("保存失败，请检查本机配置权限。\n{e}"));
            return false;
        }
        if self.custom {
            self.saved = Some(r.clone());
        }
        true
    }
    unsafe fn action(&mut self, h: HWND, id: i32) {
        match (self.view, id) {
            (_, 71) => {
                let text=concat!(
                    "LocalPlay 0.6.0   ·   EasyTier 2.7.2 (LGPL v3)\r\n",
                    "https://github.com/EasyTier/EasyTier/archive/refs/tags/v2.7.2.tar.gz\r\n",
                    "Build options: https://github.com/LuckeyInman/DST-Localplay/blob/v0.6.0/scripts/Build-Runtime.ps1\r\n\r\n",
                    include_str!("../licenses/EasyTier-LGPL.txt"),"\n",
                    include_str!("../licenses/GPL-3.txt"),"\n",
                    include_str!("../licenses/Wintun.txt"),"\n",
                    include_str!("../licenses/windows-sys-MIT.txt"));
                let view = CreateWindowExW(
                    WS_EX_APPWINDOW,
                    w("EDIT").as_ptr(),
                    null(),
                    WS_OVERLAPPEDWINDOW
                        | WS_VSCROLL
                        | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
                    CW_USEDEFAULT,
                    CW_USEDEFAULT,
                    660,
                    540,
                    h,
                    null_mut(),
                    GetModuleHandleW(null()),
                    null(),
                );
                if !view.is_null() {
                    SendMessageW(view, WM_SETFONT, GetStockObject(DEFAULT_GUI_FONT) as _, 0);
                    SetWindowTextW(
                        view,
                        w(text.replace("\r\n", "\n").replace('\n', "\r\n")).as_ptr(),
                    );
                    ShowWindow(view, SW_SHOW);
                }
            }
            (View::Home, 10) => self.show(h, View::Pick),
            (View::Pick, 60..=66) => {
                if id <= 64 && self.game != (id - 60) as usize {
                    self.game = (id - 60) as usize;
                    let port = self
                        .saved
                        .as_ref()
                        .filter(|r| self.custom && r.game == self.game)
                        .map_or(GAMES[self.game].1, |r| r.port);
                    set(h, 11, &port.to_string());
                }
                self.show(h, View::Home);
            }
            (View::Home, 16 | 17) => {
                self.custom = id == 17;
                self.restore(h);
                self.show(
                    h,
                    if self.custom && self.saved.is_none() {
                        View::Setup
                    } else {
                        View::Home
                    },
                );
            }
            (View::Home, 18) => self.show(h, View::Setup),
            (View::Setup, 57) => set(h, 12, DEFAULT_NODE),
            (View::Setup, 46) => {
                for (id, value) in &self.backup {
                    set(h, *id, value)
                }
                if self.saved.is_none() {
                    self.custom = false;
                }
                if self.saved.is_none() {
                    self.restore(h);
                }
                self.show(h, View::Home)
            }
            (View::Setup, 45) => {
                if let Some(r) = self.room(h) {
                    if self.save(h, &r) {
                        self.show(h, View::Home);
                        set(h, 33, "网络设置已保存");
                    }
                }
            }
            (View::Home, 20 | 47) => {
                let Some(r) = self.room(h) else { return };
                if !self.save(h, &r) {
                    return;
                }
                if id == 47 {
                    if let Err(e) = export(h, &r) {
                        msg(h, &format!("导出失败\n{e}"))
                    }
                } else if let Some(session) = start(h, true, r) {
                    self.session = Some(session);
                    self.show(h, View::Host);
                }
            }
            (View::Host, 22) => {
                if let Some(s) = &self.session {
                    if let Err(e) = export(h, &s.room) {
                        msg(h, &format!("导出失败\n{e}"))
                    }
                }
            }
            (View::Guest, 22) => {
                if let Some(s) = self.session.as_mut() {
                    if !s.ready {
                        return;
                    }
                    let seq = put(h, s);
                    if s.room.game != 4 {
                        launch(h, s, seq);
                    }
                }
            }
            (View::Guest, 23) => {
                if let Some(s) = &self.session {
                    put(h, s);
                }
            }
            (View::Host, 23) => {
                if let Some(s) = &mut self.session {
                    launch(h, s, 0)
                }
            }
            (View::Guest, 27 | 28) => {
                if id == 27 || SendMessageW(GetDlgItem(h, 28), BM_GETCHECK, 0, 0) == 0 {
                    if let Some(s) = &mut self.session {
                        s.stop();
                    }
                    EnableWindow(GetDlgItem(h, 27), 0);
                    set(h, 34, "入服辅助已停止，网络仍保持连接。");
                }
            }
            (_, 24) => {
                DestroyWindow(h);
            }
            _ => {}
        }
    }
    unsafe fn update(&mut self, h: HWND, status: usize, ticks: isize) {
        let Some(s) = &mut self.session else { return };
        if status != 2 && s.guide.is_some() {
            s.stop();
            EnableWindow(GetDlgItem(h, 27), 0);
            set(h, 34, "网络中断，恢复后可再次启动游戏。");
        }
        let state = match status {
            4 => "请用同一 Windows 账户授权",
            3 => "连接已停止，请重新启动",
            0 if ticks > 12 => "请检查虚拟网卡权限",
            0 => "正在启动网络",
            2 if s.host => "朋友已连接",
            2 => "已找到房主",
            _ if ticks > 25 => "仍在等待，请检查节点",
            _ if s.host => "等待朋友加入",
            _ => "正在寻找房主",
        };
        if get(h, 30) != state {
            set(h, 30, state);
            set(
                h,
                2,
                match status {
                    2 => "已连接",
                    1 => "已就绪",
                    0 => "连接中",
                    _ => "已断开",
                },
            );
        }
        if !s.host {
            let ready = status == 2;
            if s.ready != ready {
                s.ready = ready;
                EnableWindow(GetDlgItem(h, 22), ready as i32);
                if ready {
                    set(
                        h,
                        34,
                        if s.room.game == 4 {
                            "请在游戏中手动输入房主地址。"
                        } else {
                            "网络已连接，点击「加入游戏」启动游戏。"
                        },
                    );
                } else {
                    set(h, 34, "等待房主上线后再加入。");
                }
            }
        } else if !s.started && matches!(status, 1 | 2) {
            s.started = true;
            launch(h, s, 0);
        }
    }
}
pub(super) unsafe fn ui() {
    let packaged = match bundled() {
        Ok(v) => v,
        Err(e) => {
            msg(null_mut(), e);
            return;
        }
    };
    let saved = if packaged.is_none() {
        pref()
            .ok()
            .and_then(|p| std::fs::read(p.with_file_name("custom.dat")).ok())
            .and_then(|d| unseal(&d))
    } else {
        None
    };
    let game = packaged
        .as_ref()
        .or(saved.as_ref())
        .map(|r| r.game)
        .unwrap_or(0);
    let mut model = Model {
        game,
        view: View::Home,
        custom: saved.is_some(),
        prepared: None,
        session: None,
        saved,
        backup: vec![],
    };
    let instance = GetModuleHandleW(null());
    let class = w("LocalPlay04");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instance,
        lpszClassName: class.as_ptr(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        ..zeroed()
    };
    RegisterClassW(&wc);
    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
    let mut bounds = RECT {
        left: 0,
        top: 0,
        right: W,
        bottom: H,
    };
    AdjustWindowRect(&mut bounds, style, 0);
    let ww = bounds.right - bounds.left;
    let wh = bounds.bottom - bounds.top;
    let h = CreateWindowExW(
        0,
        class.as_ptr(),
        w("LocalPlay   ·   0.6.0").as_ptr(),
        style,
        ((GetSystemMetrics(SM_CXSCREEN) - ww) / 2).max(0),
        ((GetSystemMetrics(SM_CYSCREEN) - wh) / 2).max(0),
        ww,
        wh,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if h.is_null() {
        return;
    }
    let regular = font(15, false);
    let add = |id: i32, s: &str, x, y, width, height, kind: &str, flags: u32| {
        let ctl = CreateWindowExW(
            0,
            w(kind).as_ptr(),
            w(s).as_ptr(),
            WS_CHILD | flags,
            x,
            y,
            width,
            height,
            h,
            id as _,
            instance,
            null(),
        );
        SendMessageW(ctl, WM_SETFONT, regular as _, 0);
        ctl
    };
    let label = |id, s: &str, x, y, a, b| add(id, s, x, y, a, b, "STATIC", 13);
    let button = |id, s: &str, x, y, a, b| {
        add(
            id,
            s,
            x,
            y,
            a,
            b,
            "BUTTON",
            BS_OWNERDRAW as u32 | WS_TABSTOP,
        )
    };
    button(71, "许可", 285, 25, 66, 30);
    ShowWindow(GetDlgItem(h, 71), SW_SHOW);
    label(1, "LocalPlay", 28, 18, 212, 42);
    label(2, "未连接", 363, 25, 89, 29);
    label(33, "", 12, 481, 456, 30);
    for id in [1, 2, 33] {
        ShowWindow(GetDlgItem(h, id), SW_SHOW);
    }
    label(14, "选择游戏", 28, 96, 200, 23);
    button(10, "", 28, 127, 424, 72);
    label(65, "选择游戏", 28, 96, 220, 32);
    button(66, "返回", 377, 93, 75, 38);
    for (i, g) in GAMES.iter().enumerate() {
        button(60 + i as i32, g.0, 28, 145 + i as i32 * 72, 424, 62);
    }
    label(15, "联机方式", 28, 219, 200, 23);
    button(16, "快捷联机", 28, 249, 206, 72);
    button(17, "自定义网络", 246, 249, 206, 72);
    button(18, "", 28, 335, 424, 48);
    button(20, "开房并启动游戏", 28, 405, 237, 48);
    button(47, "导出朋友版 EXE", 277, 405, 175, 48);
    label(19, "", 10, 459, 460, 25);
    label(56, "", 28, 86, 300, 30);
    button(57, "恢复默认节点", 333, 86, 119, 29);
    for (id, s, x, y) in [
        (50, "共享节点", 28, 117),
        (51, "游戏端口", 348, 117),
        (52, "网络名称", 28, 200),
        (53, "网络密码", 28, 280),
        (54, "房主虚拟 IP（/24）", 28, 360),
        (55, "朋友 IP（留空随机）", 248, 360),
    ] {
        label(id, s, x, y, 195, 22);
    }
    for (id, x, y, width) in INPUTS {
        let ctl = add(
            id,
            "",
            x + 11,
            y + 10,
            width - 22,
            23,
            "EDIT",
            WS_TABSTOP | ES_AUTOHSCROLL as u32 | if id == 42 { ES_PASSWORD as u32 } else { 0 },
        );
        SendMessageW(
            ctl,
            0xc5,
            match id {
                11 => 5,
                41 => 128,
                42 => 256,
                43 | 44 => 18,
                _ => 120,
            },
            0,
        );
    }
    label(58, "", 28, 196, 426, 32);
    label(59, "", 10, 490, 460, 22);
    button(45, "保存设置", 28, 444, 264, 42);
    button(46, "取消", 304, 444, 148, 42);
    label(35, "", 204, 88, 72, 72);
    label(30, "", 18, 162, 444, 36);
    label(32, "", 12, 198, 456, 29);
    label(38, "", 12, 226, 456, 27);
    label(31, "", 8, 263, 464, 30);
    label(34, "", 10, 292, 460, 28);
    button(22, "复制入服内容", 28, 331, 229, 46);
    button(23, "复制入服内容", 269, 331, 183, 46);
    add(
        28,
        "自动切英文并入服",
        41,
        393,
        205,
        29,
        "BUTTON",
        WS_TABSTOP | BS_AUTOCHECKBOX as u32,
    );
    SendMessageW(GetDlgItem(h, 28), BM_SETCHECK, 1, 0);
    button(27, "停止辅助", 304, 390, 139, 34);
    label(37, "朋友 IP  ·  留空随机", 39, 389, 190, 32);
    button(24, "断开并退出", 150, 435, 180, 38);
    set(h, 11, &GAMES[game].1.to_string());
    set(h, 43, "10.126.126.1");
    model.restore(h);
    if packaged.is_some() {
        model.show(h, View::Guest);
        set(h, 30, "正在加入朋友的房间");
    } else {
        model.show(h, View::Home);
    }
    ShowWindow(h, SW_SHOWNORMAL);
    UpdateWindow(h);
    if let Some(room) = packaged {
        model.session = start(h, false, room);
        if model.session.is_none() {
            DestroyWindow(h);
            return;
        }
    }
    SetTimer(h, 1, 160, None);
    let mut m: MSG = zeroed();
    let mut prev: HWND = null_mut();
    let mut focus: HWND = null_mut();
    while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
        if m.message == WM_KEYDOWN && m.wParam == 27 {
            match model.view {
                View::Setup => model.action(h, 46),
                View::Pick => model.action(h, 66),
                _ => {}
            }
            continue;
        }
        if m.hwnd == h {
            match m.message {
                COMMAND => {
                    model.action(h, m.wParam as i32);
                    continue;
                }
                STATUS => {
                    model.update(h, m.wParam, m.lParam);
                    continue;
                }
                WM_TIMER => {
                    let mut pt: POINT = zeroed();
                    GetCursorPos(&mut pt);
                    let win = WindowFromPoint(pt);
                    let hot = if GetParent(win) == h
                        && matches!(GetDlgCtrlID(win),10|16..=18|20|22..=24|27|45..=47|57|60..=64|66|71)
                    {
                        win
                    } else {
                        null_mut()
                    };
                    if hot != prev {
                        for (ctl, v) in [(prev, 0), (hot, 1)] {
                            if !ctl.is_null() {
                                SetWindowLongPtrW(ctl, GWLP_USERDATA, v);
                                InvalidateRect(ctl, null(), 0);
                            }
                        }
                        prev = hot;
                    }
                    let next = GetFocus();
                    if next != focus {
                        focus = next;
                        InvalidateRect(h, null(), 0);
                    }
                    if let Some(s) = model.session.as_mut() {
                        if let Some(status) =
                            s.guide.as_mut().and_then(|c| c.try_wait().ok().flatten())
                        {
                            s.guide = None;
                            EnableWindow(GetDlgItem(h, 27), 0);
                            set(
                                h,
                                34,
                                match status.code() {
                                    Some(0) => "已发送入服按键，请在游戏内确认结果。",
                                    Some(4) => "剪贴板已改变，已停止。请重新点击加入游戏。",
                                    Some(5) => "未能切换英文，请切换输入法后手动连接。",
                                    Some(6) => "游戏窗口或按键状态改变，已停止自动输入。",
                                    _ if s.room.game == 2 => {
                                        "已请求 Steam 直连，请选角色或手动输入地址。"
                                    }
                                    _ => "未识别到连接入口，请按上方提示手动连接。",
                                },
                            );
                        }
                    }
                    continue;
                }
                _ => {}
            }
        }
        if IsDialogMessageW(h, &m) == 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    DeleteObject(regular);
}
