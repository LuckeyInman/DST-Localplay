//! Store only the validated game network profile as a Windows RCDATA resource.
//! The distribution executable remains untouched. This is portable, not secret storage.
use super::*;
use std::{io, path::Path};
const DATA: *const u16 = 10usize as _;
const PROFILE: *const u16 = 501usize as _;
unsafe fn read_profile(module: HMODULE) -> io::Result<Option<Room>> {
    let res = FindResourceW(module, PROFILE, DATA);
    if res.is_null() {
        let error = GetLastError();
        if matches!(
            error,
            ERROR_RESOURCE_DATA_NOT_FOUND
                | ERROR_RESOURCE_TYPE_NOT_FOUND
                | ERROR_RESOURCE_NAME_NOT_FOUND
                | ERROR_RESOURCE_LANG_NOT_FOUND
        ) {
            return Ok(None);
        }
        return Err(io::Error::from_raw_os_error(error as i32));
    }
    let n = SizeofResource(module, res) as usize;
    let bytes = LockResource(LoadResource(module, res)) as *const u8;
    if bytes.is_null() || !(1..=1200).contains(&n) {
        return Err(io::Error::other("朋友配置大小异常"));
    }
    let text =
        std::str::from_utf8(std::slice::from_raw_parts(bytes, n)).map_err(io::Error::other)?;
    Room::parse(text)
        .map(Some)
        .ok_or_else(|| io::Error::other("朋友配置无效"))
}
pub(super) fn bundled() -> Result<Option<Room>, &'static str> {
    unsafe { read_profile(null_mut()) }
        .map_err(|_| "无法读取内置网络设置，请让房主重新导出朋友版。")
}
unsafe fn embed(path: &Path, room: &Room) -> io::Result<()> {
    let path = w(path);
    let data = room.serialize();
    let handle = BeginUpdateResourceW(path.as_ptr(), 0);
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    if UpdateResourceW(
        handle,
        DATA,
        PROFILE,
        0,
        data.as_ptr() as _,
        data.len() as u32,
    ) == 0
    {
        let err = io::Error::last_os_error();
        EndUpdateResourceW(handle, 1);
        return Err(err);
    }
    if EndUpdateResourceW(handle, 0) == 0 {
        return Err(io::Error::last_os_error());
    }
    let module = LoadLibraryExW(
        path.as_ptr(),
        null_mut(),
        LOAD_LIBRARY_AS_DATAFILE_EXCLUSIVE,
    );
    if module.is_null() {
        return Err(io::Error::last_os_error());
    }
    let loaded = read_profile(module);
    FreeLibrary(module);
    if loaded?.as_ref() != Some(room) {
        return Err(io::Error::other("朋友版配置校验失败"));
    }
    Ok(())
}
pub(super) fn write_guest(path: &Path, r: &Room) -> io::Result<()> {
    let source = std::env::current_exe()?;
    if path == source
        || path
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("LocalPlay.exe"))
    {
        return Err(io::Error::other("请另取文件名，保留房主版程序。"));
    }
    let temp = path.with_file_name(format!("LocalPlay-{:032x}.tmp.exe", rand()));
    let mut dst = std::fs::File::create_new(&temp)?;
    let result = (|| {
        io::copy(&mut std::fs::File::open(source)?, &mut dst)?;
        dst.sync_all()?;
        drop(dst);
        unsafe { embed(&temp, r)? };
        std::fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temp);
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
}
