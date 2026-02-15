use std::path::PathBuf;
use std::process::Command;

pub struct ZfsBackend;

impl ZfsBackend {
    fn path_to_dataset(path: &PathBuf) -> String {
        let output = Command::new("zfs")
            .args(["list", "-H", "-o", "name,mountpoint"])
            .output()
            .expect("failed to run zfs — is it installed?");

        if !output.status.success() {
            panic!("zfs list failed: {}", String::from_utf8_lossy(&output.stderr));
        }

        let path_str = path.to_string_lossy();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut best = ("", 0usize);

        for line in stdout.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() >= 2 && path_str.starts_with(parts[1]) && parts[1].len() > best.1 {
                best = (parts[0], parts[1].len());
            }
        }

        if best.1 == 0 {
            panic!("no zfs dataset for path: {}", path_str);
        }
        best.0.to_string()
    }

    pub fn snapshot(source: PathBuf, destination: PathBuf) {
        let dataset = Self::path_to_dataset(&source);
        let label = destination.file_name()
            .expect("invalid destination").to_string_lossy();

        let snap = format!("{}@branch_{}", dataset, label);

        let res = Command::new("zfs").args(["snapshot", &snap]).output()
            .expect("zfs snapshot failed");
        if !res.status.success() {
            panic!("zfs snapshot: {}", String::from_utf8_lossy(&res.stderr));
        }

        let parent = dataset.rsplit_once('/').map(|(p, _)| p).unwrap_or(&dataset);
        let clone_ds = format!("{}/branch_{}", parent, label);

        let res = Command::new("zfs")
            .args(["clone", "-o", &format!("mountpoint={}", destination.display()), &snap, &clone_ds])
            .output().expect("zfs clone failed");

        if !res.status.success() {
            let _ = Command::new("zfs").args(["destroy", &snap]).output();
            panic!("zfs clone: {}", String::from_utf8_lossy(&res.stderr));
        }
    }
}
