#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    Open,
    Find,
    CloseTab,
    NextTab,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    PageNext,
    PagePrev,
    PageFirst,
    PageLast,
    Rotate,
    Copy,
    Palette,
    Save,
    SaveAs,
    Undo,
    Redo,
    /// Delete or Backspace: deletes the selected annotation.
    Delete,
}

/// `key` is Slint's `KeyEvent.text`; the .slint side maps Key.PageUp etc. to
/// "PageUp", "PageDown", "Home", "End" and Key.Tab to "\t".
pub fn resolve(key: &str, ctrl_or_meta: bool, shift: bool) -> Option<Shortcut> {
    use Shortcut::*;
    if !ctrl_or_meta {
        return match key {
            "PageDown" => Some(PageNext),
            "PageUp" => Some(PagePrev),
            "Home" => Some(PageFirst),
            "End" => Some(PageLast),
            "\u{7f}" | "\u{8}" => Some(Delete),
            _ => None,
        };
    }
    match key.to_lowercase().as_str() {
        "o" => Some(Open),
        "f" => Some(Find),
        "w" => Some(CloseTab),
        "\t" => Some(NextTab),
        "+" | "=" => Some(ZoomIn),
        "-" => Some(ZoomOut),
        "0" => Some(ZoomReset),
        "r" => Some(Rotate),
        "c" => Some(Copy),
        "k" => Some(Palette),
        "s" => Some(if shift { SaveAs } else { Save }),
        "z" => Some(if shift { Redo } else { Undo }),
        "y" if !cfg!(target_os = "macos") => Some(Redo),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_combos_map_and_unknown_is_none() {
        assert_eq!(resolve("o", true, false), Some(Shortcut::Open));
        assert_eq!(resolve("F", true, true), Some(Shortcut::Find));
        assert_eq!(resolve("=", true, false), Some(Shortcut::ZoomIn));
        assert_eq!(resolve("\t", true, false), Some(Shortcut::NextTab));
        assert_eq!(resolve("PageDown", false, false), Some(Shortcut::PageNext));
        assert_eq!(resolve("k", true, false), Some(Shortcut::Palette));
        assert_eq!(resolve("K", true, true), Some(Shortcut::Palette));
        assert_eq!(resolve("o", false, false), None);
        assert_eq!(resolve("x", true, false), None);
        assert_eq!(resolve("PageDown", true, false), None);
    }

    #[test]
    fn save_and_undo_combos() {
        assert_eq!(resolve("z", true, false), Some(Shortcut::Undo));
        assert_eq!(resolve("z", true, true), Some(Shortcut::Redo));
        assert_eq!(resolve("Z", true, true), Some(Shortcut::Redo));
        assert_eq!(resolve("s", true, false), Some(Shortcut::Save));
        assert_eq!(resolve("s", true, true), Some(Shortcut::SaveAs));
        assert_eq!(resolve("y", true, false), if cfg!(target_os = "macos") { None } else { Some(Shortcut::Redo) });
        assert_eq!(resolve("z", false, false), None);
    }

    #[test]
    fn delete_and_backspace() {
        assert_eq!(resolve("\u{7f}", false, false), Some(Shortcut::Delete));
        assert_eq!(resolve("\u{8}", false, false), Some(Shortcut::Delete));
        assert_eq!(resolve("\u{8}", true, false), None);
    }
}
