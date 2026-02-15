pub mod btrfs;

use std::path::Path;

const BTRFS_SUPER_MAGIC: i64 = 0x9123683E;
// TODO: zfs magic

pub enum FsType {
    Btrfs,
    Unknown(i64),
}

pub fn detect_filesystem(path: &Path) -> FsType {
    let c_path = match std::ffi::CString::new(path.to_string_lossy().as_bytes()) {
        Ok(p) => p,
        Err(_) => return FsType::Unknown(0),
    };

    let mut stat: libc::statfs = unsafe { std::mem::zeroed() };
    let ret = unsafe { libc::statfs(c_path.as_ptr(), &mut stat) };

    if ret != 0 {
        return FsType::Unknown(0);
    }

    match stat.f_type {
        BTRFS_SUPER_MAGIC => FsType::Btrfs,
        other => FsType::Unknown(other),
    }
}
