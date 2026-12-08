#[cfg(not(target_arch = "wasm32"))]
use std::io::Write;
use std::path::Path;

/// Web Save As: the typed name as a PDF file name; `None` if blank.
pub fn pdf_file_name(input: &str) -> Option<String> {
    let n = input.trim().replace(['/', '\\'], "_");
    if n.is_empty() {
        return None;
    }
    Some(if n.to_lowercase().ends_with(".pdf") { n } else { format!("{n}.pdf") })
}

/// Writes `<path>.tmp` beside `path`, syncs it, then renames over `path`.
/// On any failure the original is untouched and the `.tmp` is removed.
#[cfg(not(target_arch = "wasm32"))]
pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // Resolve links so the tmp sits beside the real target and the link survives.
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut name = path.as_os_str().to_owned();
    name.push(".tmp");
    let tmp = Path::new(&name);
    // File::create truncates, so a stale .tmp from a crashed save is overwritten.
    let res = std::fs::File::create(tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        if let Ok(m) = std::fs::metadata(&path) {
            let _ = f.set_permissions(m.permissions());
        }
        f.sync_all()?;
        std::fs::rename(tmp, &path)
    });
    if res.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    #[cfg(unix)]
    if res.is_ok() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::File::open(dir).and_then(|d| d.sync_all());
        }
    }
    res
}

/// Default Extract file name: `<name> (pages).pdf`.
pub fn extract_name(doc: &Path) -> String {
    let stem = doc.file_stem().map_or("Document".into(), |s| s.to_string_lossy());
    format!("{stem} (pages).pdf")
}

/// Default Protect file name: `<name> (protected).pdf`.
pub fn protected_name(doc: &Path) -> String {
    let stem = doc.file_stem().map_or("Document".into(), |s| s.to_string_lossy());
    format!("{stem} (protected).pdf")
}

/// Writes `<dir>/<base>.pdf`, or `<base> 2.pdf`, `<base> 3.pdf`… if taken. Never replaces a file.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_new(dir: &Path, base: &str, bytes: &[u8]) -> std::io::Result<std::path::PathBuf> {
    for n in 1u32.. {
        let p = dir.join(if n == 1 { format!("{base}.pdf") } else { format!("{base} {n}.pdf") });
        // create_new fails if the name exists, so a file appearing meanwhile is not overwritten either
        let mut f = match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            r => r?,
        };
        if let Err(e) = f.write_all(bytes).and_then(|_| f.sync_all()) {
            let _ = std::fs::remove_file(&p);
            return Err(e);
        }
        return Ok(p);
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::{atomic_write, extract_name, pdf_file_name, protected_name, write_new};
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
    fn atomic_write_through_symlink_updates_target() {
        let d = scratch();
        let target = d.join("real.pdf");
        let link = d.join("link.pdf");
        std::fs::write(&target, "a").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        atomic_write(&link, b"bb").unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(&target).unwrap(), b"bb");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn atomic_write_keeps_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let d = scratch();
        let p = d.join("doc.pdf");
        std::fs::write(&p, "a").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        atomic_write(&p, b"bb").unwrap();
        let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn write_new_never_overwrites() {
        let d = scratch();
        std::fs::write(d.join("a (part 1).pdf"), "old").unwrap();
        std::fs::write(d.join("a (part 1) 2.pdf"), "old").unwrap();
        assert_eq!(write_new(&d, "a (part 1)", b"x").unwrap(), d.join("a (part 1) 3.pdf"));
        assert_eq!(write_new(&d, "a (part 2)", b"y").unwrap(), d.join("a (part 2).pdf"));
        assert_eq!(std::fs::read(d.join("a (part 1).pdf")).unwrap(), b"old");
        assert_eq!(std::fs::read(d.join("a (part 1) 3.pdf")).unwrap(), b"x");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn pdf_file_name_cases() {
        assert_eq!(pdf_file_name("Report").as_deref(), Some("Report.pdf"));
        assert_eq!(pdf_file_name(" a.PDF ").as_deref(), Some("a.PDF"));
        assert_eq!(pdf_file_name("x/y").as_deref(), Some("x_y.pdf"));
        assert_eq!(pdf_file_name("  "), None);
    }

    #[test]
    fn extract_name_uses_stem() {
        assert_eq!(extract_name(std::path::Path::new("/x/Report.pdf")), "Report (pages).pdf");
        assert_eq!(extract_name(std::path::Path::new("")), "Document (pages).pdf");
    }

    #[test]
    fn protected_name_uses_stem() {
        assert_eq!(protected_name(std::path::Path::new("/x/Report.pdf")), "Report (protected).pdf");
        assert_eq!(protected_name(std::path::Path::new("")), "Document (protected).pdf");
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
