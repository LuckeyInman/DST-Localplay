use super::*;
use std::{
    io::{self, Seek, Write},
    net::Ipv4Addr,
};
use zip::{write::FileOptions, ZipWriter};

pub(crate) fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}
pub(crate) fn decode(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 || !s.is_ascii() {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fixed {
    pub home: Ipv4Addr,
    pub guest: Option<Ipv4Addr>,
}
fn usable(ip: Ipv4Addr) -> bool {
    ip.is_private() && !matches!(ip.octets()[3], 0 | 255)
}
impl Room {
    pub fn custom(
        game: usize,
        port: u16,
        node: &str,
        id: &str,
        key: &str,
        home: &str,
        guest: &str,
    ) -> Result<Self, &'static str> {
        if !valid_node(node) {
            return Err("请填写有效共享节点，例如 tcp://node.example.com:11010。");
        }
        if game >= GAMES.len() || (game != 4 && port == 0) || (game == 1 && port != 24642) {
            return Err("请检查游戏端口。星露谷使用 24642。");
        }
        if id.is_empty()
            || id.len() > 128
            || id.starts_with('-')
            || id.chars().any(|x| x.is_control() || "*?[]".contains(x))
        {
            return Err("请填写网络名，最多 128 字节，不能以短横线开头或包含通配符。");
        }
        if key.trim().is_empty() || key.len() > 256 || key.chars().any(|x| x.is_control()) {
            return Err("请填写网络密码，最多 256 字节。");
        }
        let parse = |s: &str| {
            s.strip_suffix("/24")
                .unwrap_or(s)
                .parse::<Ipv4Addr>()
                .ok()
                .filter(|ip| usable(*ip))
        };
        let home = parse(home)
            .ok_or("房主 IP 请使用私有 IPv4，例如 10.126.126.1，固定 /24，末位 1 到 254。")?;
        let guest = if guest.is_empty() {
            None
        } else {
            Some(
                parse(guest)
                    .filter(|ip| *ip != home && ip.octets()[..3] == home.octets()[..3])
                    .ok_or("朋友 IP 必须和房主同一 /24 且地址不同，也可留空自动分配。")?,
            )
        };
        Ok(Room {
            game,
            port,
            node: node.into(),
            id: id.into(),
            key: key.into(),
            fixed: Some(Fixed { home, guest }),
        })
    }
    pub fn parse_custom(s: &str) -> Option<Self> {
        if s.len() > 1200 {
            return None;
        }
        let f: Vec<_> = s.split('|').collect();
        if f.len() != 8 || f[0] != "LP2" {
            return None;
        }
        let name = String::from_utf8(decode(f[4])?).ok()?;
        let key = String::from_utf8(decode(f[5])?).ok()?;
        Self::custom(
            f[1].parse().ok()?,
            f[2].parse().ok()?,
            f[3],
            &name,
            &key,
            f[6],
            f[7],
        )
        .ok()
    }
    pub fn network(&self) -> String {
        if self.fixed.is_some() {
            self.id.clone()
        } else {
            format!("lp-{}", self.id)
        }
    }
    pub fn prefix(&self) -> u32 {
        if self.fixed.is_some() {
            24
        } else {
            20
        }
    }
    pub fn guest_slot(&self, random: u128) -> u16 {
        if let Some(f) = &self.fixed {
            let n = 1 + (random % 253) as u8;
            let last = f.guest.map(|a| a.octets()[3]).unwrap_or_else(|| {
                if n >= f.home.octets()[3] {
                    n + 1
                } else {
                    n
                }
            });
            return 1 + last as u16;
        }
        2 + (random % 4093) as u16
    }
    pub fn valid_slot(&self, slot: u16) -> bool {
        if slot == 1 {
            return true;
        }
        if let Some(f) = &self.fixed {
            return (2..=255).contains(&slot)
                && self.ip(slot) != self.ip(1)
                && f.guest.map_or(true, |a| self.ip(slot) == a.to_string());
        }
        (2..4095).contains(&slot)
    }
}
// The portable file is a credential. Only the local saved profile uses DPAPI.
pub(crate) fn write_pack<W: Write + Seek>(target: W, exe: &[u8], room: &Room) -> io::Result<()> {
    let mut archive = ZipWriter::new(target);
    let opts = FileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name,content) in [
        ("LocalPlay-Join.exe",exe),
        ("room.lp",room.code().as_bytes()),
        ("使用说明.txt","\u{feff}先完整解压，双击 LocalPlay-Join.exe，允许 Windows 网卡权限。不要单独移动程序或删除 room.lp。请保持窗口开启。仅使用可信房主的包，请勿转发，配置含网络密码。\r\n程序会使用 Windows OCR 识别前台游戏菜单，可以点击停止脚本。游戏中仍可能需要粘贴地址或命令。\r\nEasyTier 2.7.2 (LGPL v3) 对应源代码 https://github.com/EasyTier/EasyTier/archive/refs/tags/v2.7.2.tar.gz\r\n".as_bytes()),
        ("licenses/EasyTier-LGPL.txt",include_bytes!("../licenses/EasyTier-LGPL.txt")),
        ("licenses/GPL-3.txt",include_bytes!("../licenses/GPL-3.txt")),
        ("licenses/Wintun.txt",include_bytes!("../licenses/Wintun.txt")),
        ("licenses/windows-sys-MIT.txt",include_bytes!("../licenses/windows-sys-MIT.txt")),
        ("licenses/Rust-MIT.txt", include_bytes!("../licenses/Rust-MIT.txt")),
    ]{archive.start_file(name,opts)?;archive.write_all(content)?;}
    archive.finish()?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Read};
    fn fixed(guest: &str) -> Result<Room, &'static str> {
        Room::custom(
            0,
            10999,
            "udp://lan.test:11010",
            "一起玩 1",
            "中| \"&:测试",
            "10.42.1.77",
            guest,
        )
    }
    #[test]
    fn settings() {
        let r = fixed("10.42.1.1").unwrap();
        assert_eq!(r.network(), "一起玩 1");
        assert_eq!(r.ip(1), "10.42.1.77");
        assert_eq!(r.ip(r.guest_slot(9)), "10.42.1.1");
        assert_eq!(r.ip(0), "10.42.1.0");
        assert!(r.valid_slot(2));
        assert!(!r.valid_slot(3));
        assert_eq!(Room::parse(&r.code()), Some(r));
    }
    #[test]
    fn invalid() {
        for a in [
            "10.42.1.77",
            "10.42.1.0",
            "10.42.1.255",
            "10.42.2.1",
            "127.0.0.1",
            "bad",
        ] {
            assert!(fixed(a).is_err())
        }
        assert!(Room::parse("LP2|0|10999|x:2|ff|00|10.42.1.77|").is_none());
    }
    #[test]
    fn auto() {
        let r = fixed("").unwrap();
        for n in 0..500 {
            let slot = r.guest_slot(n);
            assert!(r.valid_slot(slot));
            assert_ne!(r.ip(slot), r.ip(1));
        }
        assert!(r.peer("| 10.42.1.77/24 | host |", 2));
        assert!(!r.peer("| 10.42.2.5/24 | client |", 1));
    }
    #[test]
    fn portable() {
        let mut out = Cursor::new(Vec::new());
        let r = fixed("").unwrap();
        write_pack(&mut out, b"test exe", &r).unwrap();
        let mut a = zip::ZipArchive::new(out).unwrap();
        let mut code = String::new();
        a.by_name("room.lp")
            .unwrap()
            .read_to_string(&mut code)
            .unwrap();
        assert_eq!(Room::parse(&code), Some(r));
        assert_eq!(a.by_name("LocalPlay-Join.exe").unwrap().size(), 8);
    }
}
