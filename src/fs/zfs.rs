use std::path::PathBuf;
use std::process::Command;

pub struct ZfsBackend;

impl ZfsBackend {
    /// resolve a path to its zfs dataset by matching mountpoints
    fn path_to_dataset(path: &PathBuf) -> String {
        let output = Command::new("zfs")
            .args(["list", "-H", "-o", "name,mountpoint"])
            .output()
            .expect("failed to run zfs list. is zfs-utils installed?");

        if !output.status.success() {
            panic!("zfs list failed: {}", String::from_utf8_lossy(&output.stderr));
        }

        let path_str = path.to_string_lossy();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut best_match: Option<(&str, usize)> = None;

        for line in stdout.lines() {
            let mut parts = line.splitn(2, '\t');
            let name = match parts.next() {
                Some(n) => n,
                None => continue,
            };
            let mount = match parts.next() {
                Some(m) => m.trim(),
                None => continue,
            };

            if path_str.starts_with(mount) {
                match best_match {
                    Some((_, len)) if mount.len() <= len => {}
                    _ => best_match = Some((name, mount.len())),
                }
            }
        }

        match best_match {
            Some((name, _)) => name.to_string(),
            None => panic!("no zfs dataset found for path: {}", path_str),
        }
    }

    pub fn snapshot(source: PathBuf, destination: PathBuf) {
        let dataset = Self::path_to_dataset(&source);
        let label = destination
            .file_name()
            .expect("invalid destination path")
            .to_string_lossy();

        assert!(
            label.chars().all(|c| c.is_ascii_digit()),
            "label must be a numeric OID, got: {}",
            label
        );
        let snap_name = format!("{}@branch_{}", dataset, label);

        // create snapshot
        let res = Command::new("zfs")
            .args(["snapshot", &snap_name])
            .output()
            .expect("failed to exec zfs snapshot");

        if !res.status.success() {
            panic!(
                "zfs snapshot failed: {}",
                String::from_utf8_lossy(&res.stderr)
            );
        }

        // clone snapshot to new mountpoint
        let parent_ds = dataset
            .rsplit_once('/')
            .map(|(p, _)| p)
            .unwrap_or(&dataset);
        let clone_ds = format!("{}/branch_{}", parent_ds, label);

        let res = Command::new("zfs")
            .args([
                "clone",
                "-o",
                &format!("mountpoint={}", destination.display()),
                &snap_name,
                &clone_ds,
            ])
            .output()
            .expect("failed to exec zfs clone");

        if !res.status.success() {
            // cleanup: destroy the snapshot we just created
            let _ = Command::new("zfs")
                .args(["destroy", &snap_name])
                .output();
            panic!(
                "zfs clone failed: {}",
                String::from_utf8_lossy(&res.stderr)
            );
        }
    }
}
