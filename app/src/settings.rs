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
    /// Written into new annotations; empty in the file means `default_author()`.
    pub author: String,
}

/// Desktop: `$USER`, else `$USERNAME`; web, or neither set: "User".
pub fn default_author() -> String {
    #[cfg(not(target_arch = "wasm32"))]
    for k in ["USER", "USERNAME"] {
        if let Some(v) = std::env::var(k).ok().filter(|v| !v.trim().is_empty()) {
            return v;
        }
    }
    "User".into()
}

/// Missing, corrupt or unknown values fall back to "system".
fn parse(bytes: Option<&[u8]>) -> Settings {
    let mut s: Settings = bytes.and_then(|b| serde_json::from_slice(b).ok()).unwrap_or_default();
    if !matches!(s.theme.as_str(), "light" | "dark") {
        s.theme = "system".into();
    }
    if s.author.trim().is_empty() {
        s.author = default_author();
    }
    s
}

/// Desktop: `settings_file()`; web: `localStorage["my-office.settings"]`.
pub fn load() -> Settings {
    #[cfg(target_arch = "wasm32")]
    return parse(web_storage().and_then(|st| st.get_item(WEB_KEY).ok().flatten()).as_deref().map(str::as_bytes));
    #[cfg(not(target_arch = "wasm32"))]
    settings_file().map_or_else(|| parse(None), |f| load_settings(&f))
}

pub fn save(s: &Settings) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    return web_storage()
        .ok_or("no localStorage")?
        .set_item(WEB_KEY, &serde_json::to_string(s).map_err(|e| e.to_string())?)
        .map_err(|e| format!("{e:?}"));
    #[cfg(not(target_arch = "wasm32"))]
    save_settings(&settings_file().ok_or("no config dir")?, s).map_err(|e| e.to_string())
}

#[cfg(target_arch = "wasm32")]
const WEB_KEY: &str = "my-office.settings";

#[cfg(target_arch = "wasm32")]
fn web_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// `<config dir>/my-office/settings.json`; `None` if the OS gives no config dir.
#[cfg(not(target_arch = "wasm32"))]
pub fn settings_file() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("my-office/settings.json"))
}

/// Missing, corrupt or unknown values fall back to "system".
pub fn load_settings(file: &Path) -> Settings {
    parse(std::fs::read(file).ok().as_deref())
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
        save_settings(&f, &Settings { theme: "dark".into(), ..Default::default() }).unwrap();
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

    #[test]
    fn author_defaults_and_round_trips() {
        let d = scratch("author");
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("settings.json");
        std::fs::write(&f, r#"{"theme":"dark"}"#).unwrap();
        let mut s = load_settings(&f);
        assert_eq!(s.author, default_author());
        assert!(!s.author.is_empty());
        s.author = "Budi".into();
        save_settings(&f, &s).unwrap();
        let back = load_settings(&f);
        assert_eq!((back.author.as_str(), back.theme.as_str()), ("Budi", "dark"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
