use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
};

pub const MAX_RECENT: usize = 10;

#[derive(Serialize, Deserialize, Clone)]
pub struct RecentFile {
    pub path: PathBuf,
    pub name: String,
    pub opened_at_ms: i64,
}

fn read_all(file: &Path) -> Vec<RecentFile> {
    std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Missing or corrupt file gives an empty list; entries whose file is gone are dropped.
pub fn load_recent(file: &Path) -> Vec<RecentFile> {
    let mut v = read_all(file);
    v.retain(|r| r.path.exists());
    v
}

pub fn push_recent(file: &Path, path: &Path, now_ms: i64) -> io::Result<()> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut v = read_all(file);
    v.retain(|r| r.path != path);
    v.insert(0, RecentFile { path, name, opened_at_ms: now_ms });
    v.truncate(MAX_RECENT);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, serde_json::to_vec(&v).map_err(io::Error::other)?)?;
    std::fs::rename(&tmp, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("my-office-recent-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn touch(d: &Path, n: usize) -> PathBuf {
        let p = d.join(format!("f{n}.pdf"));
        std::fs::write(&p, b"x").unwrap();
        p
    }

    #[test]
    fn push_recent_moves_existing_to_front_and_caps_at_10() {
        let d = scratch("push");
        let f = d.join("sub/recent.json"); // parent created on demand
        let paths: Vec<_> = (0..12).map(|i| touch(&d, i)).collect();
        for (i, p) in paths.iter().enumerate() {
            push_recent(&f, p, i as i64).unwrap();
        }
        push_recent(&f, &paths[5], 99).unwrap();
        let v = load_recent(&f);
        assert_eq!(v.len(), MAX_RECENT);
        assert_eq!((v[0].name.as_str(), v[0].opened_at_ms), ("f5.pdf", 99));
        assert_eq!(v.iter().filter(|r| r.name == "f5.pdf").count(), 1);
        assert_eq!(v[1].name, "f11.pdf");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn load_recent_from_missing_or_corrupt_file_is_empty() {
        let d = scratch("corrupt");
        assert!(load_recent(&d.join("none.json")).is_empty());
        std::fs::write(d.join("bad.json"), "{nope").unwrap();
        assert!(load_recent(&d.join("bad.json")).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn load_recent_drops_files_that_no_longer_exist() {
        let d = scratch("gone");
        let f = d.join("r.json");
        let (a, b) = (touch(&d, 1), touch(&d, 2));
        push_recent(&f, &a, 1).unwrap();
        push_recent(&f, &b, 2).unwrap();
        std::fs::remove_file(&a).unwrap();
        let v = load_recent(&f);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].name, "f2.pdf");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn push_recent_leaves_no_tmp_file() {
        let d = scratch("tmp");
        push_recent(&d.join("r.json"), &touch(&d, 1), 1).unwrap();
        assert!(!d.join("r.json.tmp").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
