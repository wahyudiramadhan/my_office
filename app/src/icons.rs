use crate::commands::{action, shortcut_label, Command};
use crate::CommandItem;
use slint::{Color, Image};

/// Lucide icon by file name (without `.svg`); unknown names give an empty image.
pub fn get(name: &str) -> Image {
    macro_rules! icons {
        ($($n:literal),* $(,)?) => {
            match name {
                $($n => include_bytes!(concat!("../ui/icons/", $n, ".svg")).as_slice(),)*
                _ => return Image::default(),
            }
        };
    }
    let svg = icons![
        "arrow-right-left", "badge-check", "book-open", "bookmark", "chevron-down",
        "chevron-left", "chevron-right", "chevron-up", "chevrons-down", "chevrons-up",
        "circle", "circle-question-mark", "columns-2", "command", "copy", "file-down", "file-input",
        "file-output", "file-pen", "file-plus", "file-text", "file", "files", "folder-open",
        "hand", "hash", "highlighter", "house", "info", "layers", "layout-grid", "lock", "maximize",
        "menu", "message-square", "monitor", "moon", "mouse-pointer-2", "move-horizontal",
        "paperclip", "pen-line", "pen", "pencil", "plus", "printer", "rectangle-horizontal",
        "redo-2", "rotate-ccw", "rotate-cw", "save", "scan-text", "scan", "scissors", "scroll-text",
        "search", "shield", "square", "stamp", "sun-moon", "sun", "tag", "text-cursor-input", "trash",
        "type", "undo-2", "user", "x", "zoom-in", "zoom-out",
    ];
    Image::load_from_svg_data(svg).unwrap_or_default()
}

pub fn command_item(c: &Command) -> CommandItem {
    let tint = match c.tool {
        Some((_, hex)) => {
            let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
            Color::from_rgb_u8((v >> 16) as u8, (v >> 8) as u8, v as u8)
        }
        None => Color::from_argb_u8(0, 0, 0, 0),
    };
    let shortcut = c.shortcut.map(|s| shortcut_label(s, cfg!(target_os = "macos")));
    CommandItem {
        id: c.id.into(),
        title: c.title.into(),
        category: c.category.into(),
        icon: get(c.icon),
        shortcut: shortcut.unwrap_or_default().into(),
        enabled: action(c.id).is_some(),
        tint,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands;

    #[test]
    fn every_command_icon_loads() {
        for c in commands::all() {
            let s = get(c.icon).size();
            assert!(s.width > 0 && s.height > 0, "{} ({})", c.id, c.icon);
        }
    }

    #[test]
    fn unknown_icon_is_empty_and_items_map() {
        assert_eq!(get("nope").size().width, 0);
        let open = command_item(commands::find("file.open").unwrap());
        assert!(open.enabled);
        assert_eq!(open.tint.alpha(), 0);
        let save = command_item(commands::find("file.save").unwrap());
        assert!(save.enabled);
        assert!(!command_item(commands::find("file.print").unwrap()).enabled);
        let export = command_item(commands::find("tool.export").unwrap());
        assert_eq!(export.tint, Color::from_rgb_u8(0x2b, 0x6f, 0xd6));
    }
}
