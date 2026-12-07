use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Settings {
    /// "system" | "light" | "dark"
    pub theme: String,
}

/// `<config dir>/my-office/settings.json`; `None` if the OS gives no config dir.
pub fn settings_file() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("my-office/settings.json"))
}

/// Missing, corrupt or unknown values fall back to "system".
pub fn load_settings(file: &Path) -> Settings {
    let mut s: Settings = std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if !matches!(s.theme.as_str(), "light" | "dark") {
        s.theme = "system".into();
    }
    s
}

pub fn save_settings(file: &Path, s: &Settings) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, serde_json::to_vec(s).map_err(io::Error::other)?)?;
    std::fs::rename(&tmp, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("my-office-settings-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn save_then_load_round_trips_and_leaves_no_tmp() {
        let d = scratch("rt");
        let f = d.join("sub/settings.json");
        save_settings(&f, &Settings { theme: "dark".into() }).unwrap();
        assert_eq!(load_settings(&f).theme, "dark");
        assert!(!d.join("sub/settings.json.tmp").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn missing_corrupt_or_unknown_theme_gives_system() {
        let d = scratch("bad");
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(load_settings(&d.join("none.json")).theme, "system");
        std::fs::write(d.join("bad.json"), "{nope").unwrap();
        assert_eq!(load_settings(&d.join("bad.json")).theme, "system");
        std::fs::write(d.join("odd.json"), r#"{"theme":"purple"}"#).unwrap();
        assert_eq!(load_settings(&d.join("odd.json")).theme, "system");
        let _ = std::fs::remove_dir_all(&d);
    }
}
