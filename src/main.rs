#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
fn main() {
    desktop::run()
}
#[cfg(not(windows))]
fn main() {
    println!("LocalPlay requires Windows x64");
}

struct Game(&'static str, u16, u32, &'static str, &'static str);
const GAMES: [Game; 5] = [
    Game(
        "饥荒联机版",
        10999,
        322330,
        "在「创建游戏」载入原存档，保留原在线模式。",
        "主菜单按 ~ 打开控制台，粘贴后回车。",
    ),
    Game(
        "星露谷物语",
        24642,
        413150,
        "合作 → 主持，载入农场，给每位朋友留一间小屋。",
        "合作 → 加入局域网游戏，粘贴 IP。",
    ),
    Game(
        "泰拉瑞亚",
        7777,
        105600,
        "多人模式 → 开服并游戏，使用下方端口。",
        "多人模式 → 通过 IP 加入，粘贴 IP，再填端口。",
    ),
    Game(
        "方舟：生存飞升",
        7777,
        2399830,
        "请先在本机运行 ASA 专用服务器。按钮仅启动客户端。",
        "主菜单启用控制台，按 ~ 粘贴命令并回车。",
    ),
    Game(
        "其他局域网游戏",
        0,
        0,
        "手动启动游戏并开服，需要支持 IPv4 直连。",
        "手动启动游戏，在直连页面粘贴 IP，按需填端口。",
    ),
];
const DEFAULT_NODE: &str = "dreamlife.indevs.in:11010";
#[derive(Clone, Debug, PartialEq)]
struct Room {
    game: usize,
    port: u16,
    node: String,
    id: String,
    key: String,
}
fn valid_node(s: &str) -> bool {
    let Some((h, p)) = s.split_once(':') else {
        return false;
    };
    h.len() <= 100
        && h.split('.').all(|x| {
            !x.is_empty()
                && x.len() <= 63
                && !x.starts_with('-')
                && !x.ends_with('-')
                && x.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
        && p.parse::<u16>().unwrap_or(0) > 0
        && p.bytes().all(|x| x.is_ascii_digit())
}
impl Room {
    fn parse(s: &str) -> Option<Self> {
        let f: Vec<_> = s.trim().split('|').collect();
        if f.len() != 6
            || f[0] != "LP1"
            || !valid_node(f[3])
            || f[4].len() != 16
            || f[5].len() != 32
            || ![f[4], f[5]]
                .iter()
                .all(|s| s.bytes().all(|x| x.is_ascii_hexdigit()))
        {
            return None;
        }
        let game = f[1].parse::<usize>().ok()?;
        let port = f[2].parse::<u16>().ok()?;
        if game >= GAMES.len() || (game != 4 && port == 0) || (game == 1 && port != 24642) {
            return None;
        }
        Some(Self {
            game,
            port,
            node: f[3].into(),
            id: f[4].into(),
            key: f[5].into(),
        })
    }
    fn code(&self) -> String {
        format!(
            "LP1|{}|{}|{}|{}|{}",
            self.game, self.port, self.node, self.id, self.key
        )
    }
    fn ip(&self, slot: u16) -> String {
        let num = u16::from_str_radix(&self.id[..4], 16).unwrap();
        format!(
            "10.{}.{}.{}",
            32 + (num >> 8) % 192,
            ((num & 15) << 4) + (slot >> 8),
            slot & 255
        )
    }
    fn paste(&self) -> String {
        let ip = self.ip(1);
        match self.game {
            0 => format!("c_connect(\"{ip}\",{})", self.port),
            3 => format!("open {ip}:{}", self.port),
            _ => ip,
        }
    }
    fn peer(&self, table: &str, slot: u16) -> bool {
        table
            .lines()
            .filter_map(|line| line.split('|').nth(1)?.trim().split_once('/'))
            .any(|(ip, _)| {
                if slot != 1 {
                    return ip == self.ip(1);
                }
                ip.parse::<std::net::Ipv4Addr>().is_ok_and(|a| {
                    (u32::from(a) >> 12)
                        == (u32::from(self.ip(1).parse::<std::net::Ipv4Addr>().unwrap()) >> 12)
                }) && ip != self.ip(1)
            })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Room {
        Room::parse(
            "LP1|0|10999|example.com:11010|0000000000000000|12345678123456781234567812345678",
        )
        .unwrap()
    }
    #[test]
    fn invite() {
        let r = sample();
        assert_eq!(Room::parse(&r.code()), Some(r));
    }
    #[test]
    fn reject() {
        for bad in [
            "",
            "abc",
            "node:0",
            "x:99999",
            "x:1 -p",
            "https://a:1",
            "a&b:2",
            "x:3\n",
        ] {
            assert!(!valid_node(bad))
        }
        for bad in ["LP1|8|1", "LP1|0|0", "LP1|1|1"] {
            assert!(Room::parse(&sample().code().replace("LP1|0|10999", bad)).is_none())
        }
    }
    #[test]
    fn games() {
        let mut r = sample();
        for (g, want) in [
            "c_connect(\"10.32.0.1\",10999)",
            "10.32.0.1",
            "10.32.0.1",
            "open 10.32.0.1:7777",
            "10.32.0.1",
        ]
        .iter()
        .enumerate()
        {
            r.game = g;
            r.port = GAMES[g].1;
            assert_eq!(&r.paste(), want)
        }
    }
    #[test]
    fn peers() {
        let r = sample();
        let s = "| 10.32.0.1/20 | Host |\n| 10.32.12.121/20 | Guest |";
        assert!(r.peer(s, 1));
        assert!(r.peer(s, 3210));
        assert!(!r.peer("| 10.32.0.11/20 | Guest |", 11));
        assert!(!r.peer("| 10.32.0.1/20 | Local |", 1))
    }
}
