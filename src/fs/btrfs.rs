use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

pub struct BtrfsBackend;

impl BtrfsBackend {
    pub fn snapshot(source: PathBuf, destination: PathBuf) {
        let src = std::ffi::CString::new(source.as_os_str().as_bytes())
            .expect("invalid source path");
        let dst = std::ffi::CString::new(destination.as_os_str().as_bytes())
            .expect("invalid destination path");

        let rc = unsafe {
            btrfsutil_sys::btrfs_util_create_snapshot(
                src.as_ptr(),
                dst.as_ptr(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };

        if rc != 0 {
            panic!(
                "btrfs snapshot failed (code: {}). is PGDATA on a btrfs subvolume?",
                rc
            );
        }
    }
}
