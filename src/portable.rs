//! Single-file export. Only validated Room data is stored after the unsigned
//! executable. Anyone receiving the file can read the network credentials.
use super::*;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
    time::Duration,
};
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MoveFileW, MOVEFILE_REPLACE_EXISTING};

const MAGIC: &[u8; 16] = b"LocalPlayRoom005";
const TRAILER: u64 = 20;

fn read_profile(file: &mut File) -> io::Result<Option<Room>> {
    let end = file.seek(SeekFrom::End(-(TRAILER as i64)))?;
    let mut trailer = [0; TRAILER as usize];
    file.read_exact(&mut trailer)?;
    if &trailer[4..] != MAGIC {
        return Ok(None);
    }
    let n = u32::from_le_bytes(trailer[..4].try_into().unwrap()) as u64;
    if !(1..=1200).contains(&n) || n >= end {
        return Err(io::Error::other("朋友配置大小异常"));
    }
    file.seek(SeekFrom::Start(end - n))?;
    let mut data = vec![0; n as usize];
    file.read_exact(&mut data)?;
    Room::parse(std::str::from_utf8(&data).map_err(io::Error::other)?)
        .map(Some)
        .ok_or_else(|| io::Error::other("朋友配置无效"))
}

fn busy(err: &io::Error) -> bool {
    matches!(err.raw_os_error(), Some(5 | 32 | 33))
}
fn retry<T>(mut op: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for ms in [50, 100, 200, 300, 400, 500] {
        match op() {
            Err(e) if busy(&e) => std::thread::sleep(Duration::from_millis(ms)),
            result => return result,
        }
    }
    op()
}
pub(super) fn bundled() -> Result<Option<Room>, &'static str> {
    retry(|| read_profile(&mut File::open(std::env::current_exe()?)?))
        .map_err(|_| "无法读取内置网络设置，请让房主重新导出朋友版。")
}

fn publish(temp: &Path, path: &Path) -> io::Result<PathBuf> {
    match retry(|| {
        if unsafe {
            MoveFileExW(
                w(temp).as_ptr(),
                w(path).as_ptr(),
                MOVEFILE_REPLACE_EXISTING,
            )
        } != 0
        {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }) {
        Ok(()) => return Ok(path.into()),
        Err(e) if busy(&e) && path.is_file() => {}
        Err(e) => return Err(e),
    }
    // Never overwrite a numbered file the user did not select.
    for i in 2..=999 {
        let mut name = path.file_stem().unwrap().to_owned();
        name.push(format!(" ({i}).exe"));
        let alt = path.with_file_name(name);
        if unsafe { MoveFileW(w(temp).as_ptr(), w(&alt).as_ptr()) } != 0 {
            return Ok(alt);
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::AlreadyExists {
            return Err(e);
        }
    }
    Err(io::Error::other("请另选文件名"))
}

pub(super) fn write_guest(path: &Path, r: &Room) -> io::Result<PathBuf> {
    let source = std::env::current_exe()?;
    if path == source
        || path.file_name().is_some_and(|n| {
            n.eq_ignore_ascii_case("LocalPlay.exe")
                || source
                    .file_name()
                    .is_some_and(|s| s.eq_ignore_ascii_case(n))
        })
    {
        return Err(io::Error::other("请另取文件名，保留房主版程序。"));
    }
    let mut input = retry(|| File::open(&source))
        .map_err(|e| io::Error::other(format!("读取房主版失败：{e}")))?;
    let temp = path.with_file_name(format!("LocalPlay-{:032x}.tmp", rand()));
    let mut dst = OpenOptions::new()
        .create_new(true)
        .read(true)
        .write(true)
        .open(&temp)
        .map_err(|e| io::Error::other(format!("无法创建临时文件，请换一个保存目录：{e}")))?;
    let result = (move || -> io::Result<()> {
        io::copy(&mut input, &mut dst)?;
        let data = r.serialize();
        dst.write_all(data.as_bytes())?;
        dst.write_all(&(data.len() as u32).to_le_bytes())?;
        dst.write_all(MAGIC)?;
        dst.sync_all()?;
        if read_profile(&mut dst)?.as_ref() != Some(r) {
            return Err(io::Error::other("配置校验失败"));
        }
        Ok(())
    })()
    .map_err(|e| io::Error::other(format!("写入或校验朋友版失败：{e}")))
    .and_then(|_| {
        publish(&temp, path)
            .map_err(|e| io::Error::other(format!("保存朋友版失败，请换一个目录或文件名：{e}")))
    });
    if let Err(ref e) = result {
        if retry(|| fs::remove_file(&temp)).is_err() && temp.exists() {
            return Err(io::Error::other(format!(
                "{e}\n请删除含网络配置的临时文件：{}",
                temp.display()
            )));
        }
    }
    result
}
pub(super) fn example() -> Room {
    Room::custom(
        0,
        10999,
        "tcp://example.com:11010",
        "朋友专用",
        "test-only",
        "10.42.3.9",
        "10.42.3.11",
    )
    .unwrap()
}

// Exercise the actual release executable without making network connections.
pub(super) fn check_export() -> io::Result<()> {
    let folder = std::env::temp_dir().join(format!("lp-check-{:032x}", rand()));
    std::fs::create_dir(&folder)?;
    let dir = Temp(folder);
    let file = dir.0.join("LocalPlay-Join.exe");
    write_guest(&file, &example())?;
    let status = Command::new(file)
        .current_dir(&dir.0)
        .arg("--check-embedded")
        .status()?;
    if !status.success() {
        return Err(io::Error::other("standalone export failed"));
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_file() {
        let dir = Temp(std::env::temp_dir().join(format!("lp-test-{:032x}", rand())));
        std::fs::create_dir(&dir.0).unwrap();
        let exe = dir.0.join("朋友.exe");
        write_guest(&exe, &example()).unwrap();
        let renamed = dir.0.join("renamed.exe");
        std::fs::rename(exe, &renamed).unwrap();
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
        let result = Command::new(renamed)
            .current_dir(&dir.0)
            .args(["--exact", "desktop::portable::tests::embedded_profile"])
            .env("LP_CHILD_TEST", "1")
            .status()
            .unwrap();
        assert!(result.success());
        assert!(bundled().unwrap().is_none());
    }
    #[test]
    fn embedded_profile() {
        if std::env::var_os("LP_CHILD_TEST").is_some() {
            let room = bundled().unwrap().unwrap();
            assert_eq!(room, example());
            assert_eq!(room.ip(room.guest_slot(1)), "10.42.3.11");
        }
    }

    fn folder() -> Temp {
        let dir = Temp(std::env::temp_dir().join(format!("lp-test-{:032x}", rand())));
        fs::create_dir(&dir.0).unwrap();
        dir
    }
    fn lock(path: &Path) -> File {
        use std::os::windows::fs::OpenOptionsExt;
        OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(path)
            .unwrap()
    }
    #[test]
    fn temporary_lock_retries() {
        let dir = folder();
        let temp = dir.0.join("stage.tmp");
        let target = dir.0.join("朋友.exe");
        fs::write(&temp, b"new").unwrap();
        let guard = lock(&temp);
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(180));
            drop(guard);
        });
        assert_eq!(publish(&temp, &target).unwrap(), target);
        release.join().unwrap();
        assert_eq!(fs::read(target).unwrap(), b"new");
    }
    #[test]
    fn locked_destination_preserves_both_existing_files() {
        let dir = folder();
        let target = dir.0.join("朋友.exe");
        let second = dir.0.join("朋友 (2).exe");
        fs::write(&target, b"old").unwrap();
        fs::write(&second, b"keep").unwrap();
        let guard = lock(&target);
        let saved = write_guest(&target, &example()).unwrap();
        drop(guard);
        assert_eq!(saved, dir.0.join("朋友 (3).exe"));
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert_eq!(fs::read(second).unwrap(), b"keep");
        assert_eq!(
            read_profile(&mut File::open(saved).unwrap()).unwrap(),
            Some(example())
        );
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 3);
    }
    #[test]
    fn invalid_trailer_rejected() {
        let dir = folder();
        let file = dir.0.join("bad.tmp");
        fs::write(
            &file,
            [&b"test"[..], &u32::MAX.to_le_bytes(), MAGIC].concat(),
        )
        .unwrap();
        assert!(read_profile(&mut File::open(file).unwrap()).is_err());
    }
}
