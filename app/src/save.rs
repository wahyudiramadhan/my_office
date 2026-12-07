use std::io::Write;
use std::path::Path;

/// Writes `<path>.tmp` beside `path`, syncs it, then renames over `path`.
/// On any failure the original is untouched and the `.tmp` is removed.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut name = path.as_os_str().to_owned();
    name.push(".tmp");
    let tmp = Path::new(&name);
    // File::create truncates, so a stale .tmp from a crashed save is overwritten.
    let res = std::fs::File::create(tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(tmp, path)
    });
    if res.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    res
}

#[cfg(test)]
mod tests {
    use super::atomic_write;
    use std::path::PathBuf;

    fn scratch() -> PathBuf {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let d = std::env::temp_dir().join(format!("atomic-write-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn atomic_write_replaces_and_leaves_no_tmp() {
        let d = scratch();
        let p = d.join("doc.pdf");
        std::fs::write(&p, "a").unwrap();
        std::fs::write(d.join("doc.pdf.tmp"), "stale junk").unwrap();
        atomic_write(&p, b"bb").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"bb");
        assert!(!d.join("doc.pdf.tmp").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn atomic_write_failure_keeps_original() {
        use std::os::unix::fs::PermissionsExt;
        let d = scratch();
        let p = d.join("doc.pdf");
        std::fs::write(&p, "a").unwrap();
        let set = |m| std::fs::set_permissions(&d, std::fs::Permissions::from_mode(m)).unwrap();
        set(0o555);
        // Root ignores permissions: if a probe file can be created, skip.
        let root = std::fs::write(d.join("probe"), "").is_ok();
        let res = if root { None } else { Some(atomic_write(&p, b"bb")) };
        set(0o755);
        if let Some(res) = res {
            assert!(res.is_err());
            assert_eq!(std::fs::read(&p).unwrap(), b"a");
            assert!(!d.join("doc.pdf.tmp").exists());
        }
        std::fs::remove_dir_all(&d).unwrap();
    }
}
