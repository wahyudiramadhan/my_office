#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    AllTools,
    Read,
    Edit,
    Convert,
    ESign,
}

impl Mode {
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Mode {
        match s {
            "read" => Mode::Read,
            "edit" => Mode::Edit,
            "convert" => Mode::Convert,
            "esign" => Mode::ESign,
            _ => Mode::AllTools,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    CloseTab,
    Home,
    NextTab,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    FitWidth,
    FitPage,
    Rotate,
    ViewSingle,
    ViewContinuous,
    ViewTwoPage,
    PageFirst,
    PagePrev,
    PageNext,
    PageLast,
    SearchText,
    Palette,
    Organize,
    Info,
    ThemeLight,
    ThemeDark,
    ThemeSystem,
    ThemeToggle,
    RotatePagesCw,
    RotatePagesCcw,
    DeletePages,
    InsertPages,
    ExtractPages,
    SplitPages,
    Save,
    SaveAs,
    Undo,
    Redo,
    AnnotComment,
    AnnotHighlight,
    AnnotPen,
    AnnotDraw,
    AddComments,
    AddStamp,
    FillSign,
    Author,
    Combine,
    Protect,
}

pub struct Command {
    pub id: &'static str,
    pub title: &'static str,
    pub category: &'static str,
    pub icon: &'static str,
    pub shortcut: Option<&'static str>,
    /// (order, hex color) when the command is also a tool card.
    pub tool: Option<(u8, &'static str)>,
    pub modes: &'static [Mode],
}

const fn c(
    id: &'static str,
    title: &'static str,
    category: &'static str,
    icon: &'static str,
    shortcut: Option<&'static str>,
) -> Command {
    Command { id, title, category, icon, shortcut, tool: None, modes: &[] }
}

const fn t(
    id: &'static str,
    title: &'static str,
    category: &'static str,
    icon: &'static str,
    order: u8,
    color: &'static str,
    modes: &'static [Mode],
) -> Command {
    Command { id, title, category, icon, shortcut: None, tool: Some((order, color)), modes }
}

use Mode::{Convert, ESign, Edit};

static ALL: &[Command] = &[
    c("file.open", "Open…", "File", "folder-open", Some("Mod+O")),
    c("tab.close", "Close tab", "File", "x", Some("Mod+W")),
    c("app.home", "Home", "File", "house", None),
    c("tab.next", "Next tab", "File", "arrow-right-left", Some("Ctrl+Tab")),
    c("doc.info", "Document properties", "File", "info", None),
    c("file.save", "Save", "File", "save", Some("Mod+S")),
    c("file.save-as", "Save as…", "File", "save", Some("Mod+Shift+S")),
    c("edit.undo", "Undo", "Edit", "undo-2", Some("Mod+Z")),
    c("edit.redo", "Redo", "Edit", "redo-2", Some("Mod+Shift+Z")),
    c("file.print", "Print…", "File", "printer", Some("Mod+P")),
    c("view.zoom-in", "Zoom in", "View", "zoom-in", Some("Mod++")),
    c("view.zoom-out", "Zoom out", "View", "zoom-out", Some("Mod+-")),
    c("view.zoom-reset", "Actual size", "View", "scan", Some("Mod+0")),
    c("view.fit-width", "Fit width", "View", "move-horizontal", None),
    c("view.fit-page", "Fit page", "View", "maximize", None),
    c("view.rotate", "Rotate view", "View", "rotate-cw", Some("Mod+R")),
    c("view.single", "Single page", "View", "file", None),
    c("view.continuous", "Continuous", "View", "scroll-text", None),
    c("view.two-page", "Two pages", "View", "book-open", None),
    c("page.first", "First page", "Navigate", "chevrons-up", Some("Home")),
    c("page.prev", "Previous page", "Navigate", "chevron-up", Some("PageUp")),
    c("page.next", "Next page", "Navigate", "chevron-down", Some("PageDown")),
    c("page.last", "Last page", "Navigate", "chevrons-down", Some("End")),
    c("search.text", "Search text", "Navigate", "search", Some("Mod+F")),
    c("app.palette", "Find tools and commands", "Navigate", "command", Some("Mod+K")),
    c("theme.light", "Light theme", "Appearance", "sun", None),
    c("theme.dark", "Dark theme", "Appearance", "moon", None),
    c("theme.system", "System theme", "Appearance", "monitor", None),
    c("theme.toggle", "Toggle theme", "Appearance", "sun-moon", None),
    t("tool.organize", "Organize pages", "Organize pages", "layout-grid", 6, "#22a35a", &[Edit]),
    t("tool.export", "Export a PDF", "Convert", "file-output", 1, "#2b6fd6", &[Convert]),
    t("tool.fill-sign", "Fill & Sign", "E-Sign", "pen-line", 2, "#8b5cf6", &[ESign]),
    t("tool.edit", "Edit a PDF", "Edit", "file-pen", 3, "#e5484d", &[Edit]),
    t("tool.create", "Create a PDF", "Convert", "file-plus", 4, "#e5484d", &[Convert]),
    t("tool.combine", "Combine files", "Convert", "files", 5, "#2b6fd6", &[Convert]),
    t("tool.comments", "Add comments", "Comments", "message-square", 7, "#e8a317", &[Edit]),
    t("tool.ocr", "Scan & OCR", "Convert", "scan-text", 8, "#22a35a", &[Edit, Convert]),
    t("tool.protect", "Protect a PDF", "E-Sign", "shield", 9, "#2b6fd6", &[ESign]),
    t("tool.redact", "Redact a PDF", "Edit", "rectangle-horizontal", 10, "#e5484d", &[Edit]),
    t("tool.compress", "Compress a PDF", "Convert", "file-down", 11, "#e5484d", &[Edit, Convert]),
    t("tool.form", "Prepare a form", "E-Sign", "text-cursor-input", 12, "#8b5cf6", &[ESign]),
    t("tool.stamp", "Add a stamp", "Edit", "stamp", 13, "#8b5cf6", &[Edit]),
    t("tool.certificate", "Use a certificate", "E-Sign", "badge-check", 14, "#22a35a", &[ESign]),
    c("page.rotate-cw", "Rotate pages clockwise", "Pages", "rotate-cw", None),
    c("page.rotate-ccw", "Rotate pages counterclockwise", "Pages", "rotate-ccw", None),
    c("page.delete", "Delete pages", "Pages", "trash", None),
    c("page.insert", "Insert pages from file…", "Pages", "file-input", None),
    c("page.extract", "Extract pages…", "Pages", "file-output", None),
    c("page.split", "Split document…", "Pages", "scissors", None),
    c("page.labels", "Page labels", "Organize pages", "tag", None),
    c("page.number", "Number pages…", "Organize pages", "hash", None),
    c("annot.comment", "Comment", "Comments", "message-square", None),
    c("annot.highlight", "Highlight", "Comments", "highlighter", None),
    c("annot.pen", "Pen", "Comments", "pen", None),
    c("annot.draw", "Draw", "Comments", "pencil", None),
    c("app.author", "Author name…", "Comments", "user", None),
    c("app.help", "Help", "Help", "circle-question-mark", None),
];

pub fn all() -> &'static [Command] {
    ALL
}

pub fn find(id: &str) -> Option<&'static Command> {
    ALL.iter().find(|c| c.id == id)
}

/// `None` means "Segera" (not implemented yet).
pub fn action(id: &str) -> Option<Action> {
    use Action::*;
    Some(match id {
        "file.open" => Open,
        "tab.close" => CloseTab,
        "app.home" => Home,
        "tab.next" => NextTab,
        "doc.info" => Info,
        "view.zoom-in" => ZoomIn,
        "view.zoom-out" => ZoomOut,
        "view.zoom-reset" => ZoomReset,
        "view.fit-width" => FitWidth,
        "view.fit-page" => FitPage,
        "view.rotate" => Rotate,
        "view.single" => ViewSingle,
        "view.continuous" => ViewContinuous,
        "view.two-page" => ViewTwoPage,
        "page.first" => PageFirst,
        "page.prev" => PagePrev,
        "page.next" => PageNext,
        "page.last" => PageLast,
        "search.text" => SearchText,
        "app.palette" => Palette,
        "theme.light" => ThemeLight,
        "theme.dark" => ThemeDark,
        "theme.system" => ThemeSystem,
        "theme.toggle" => ThemeToggle,
        "tool.organize" => Organize,
        "page.rotate-cw" => RotatePagesCw,
        "page.rotate-ccw" => RotatePagesCcw,
        "page.delete" => DeletePages,
        "page.insert" => InsertPages,
        "page.extract" => ExtractPages,
        "page.split" => SplitPages,
        "file.save" => Save,
        "file.save-as" => SaveAs,
        "edit.undo" => Undo,
        "edit.redo" => Redo,
        "annot.comment" => AnnotComment,
        "annot.highlight" => AnnotHighlight,
        "annot.pen" => AnnotPen,
        "annot.draw" => AnnotDraw,
        "tool.comments" => AddComments,
        "tool.stamp" => AddStamp,
        "tool.fill-sign" => FillSign,
        "app.author" => Author,
        "tool.combine" => Combine,
        "tool.protect" => Protect,
        _ => return None,
    })
}

pub fn filter(query: &str) -> Vec<&'static Command> {
    let q = query.trim().to_lowercase();
    ALL.iter()
        .filter(|c| {
            q.is_empty()
                || c.title.to_lowercase().contains(&q)
                || c.category.to_lowercase().contains(&q)
        })
        .collect()
}

pub fn tools(mode: Mode) -> Vec<&'static Command> {
    let mut v: Vec<_> = ALL
        .iter()
        .filter(|c| c.tool.is_some() && (mode == Mode::AllTools || c.modes.contains(&mode)))
        .collect();
    v.sort_by_key(|c| c.tool.map(|t| t.0));
    v
}

/// "Mod+Shift+Z" -> "⇧⌘Z" (mac) / "Ctrl+Shift+Z".
pub fn shortcut_label(s: &str, mac: bool) -> String {
    let Some(rest) = s.strip_prefix("Mod+") else {
        return s.to_string();
    };
    let (shift, key) = match rest.strip_prefix("Shift+") {
        Some(k) => (true, k),
        None => (false, rest),
    };
    if mac {
        format!("{}⌘{key}", if shift { "⇧" } else { "" })
    } else {
        format!("Ctrl+{}{key}", if shift { "Shift+" } else { "" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_unique() {
        let mut ids: Vec<_> = all().iter().map(|c| c.id).collect();
        ids.sort();
        let n = ids.len();
        ids.dedup();
        assert_eq!(n, ids.len());
    }

    #[test]
    fn filter_is_case_insensitive_and_matches_category() {
        let ids: Vec<_> = filter("PAGE").iter().map(|c| c.id).collect();
        assert!(ids.contains(&"page.delete"));
        assert!(ids.contains(&"tool.organize"));
        assert_eq!(filter("  ").len(), all().len());
        assert!(filter("zzz").is_empty());
    }

    #[test]
    fn tools_follow_mode() {
        let ids = |m| tools(m).iter().map(|c| c.id).collect::<Vec<_>>();
        let all_tools = ids(Mode::AllTools);
        assert_eq!(all_tools.len(), 14);
        assert_eq!(all_tools[0], "tool.export");
        assert_eq!(all_tools[13], "tool.certificate");
        assert_eq!(
            ids(Mode::ESign),
            ["tool.fill-sign", "tool.protect", "tool.form", "tool.certificate"]
        );
        assert!(ids(Mode::Read).is_empty());
        assert_eq!(Mode::from_str("edit"), Mode::Edit);
        assert_eq!(Mode::from_str("?"), Mode::AllTools);
    }

    #[test]
    fn only_listed_commands_are_active() {
        let active = [
            "file.open", "tab.close", "app.home", "tab.next", "doc.info", "view.zoom-in",
            "view.zoom-out", "view.zoom-reset", "view.fit-width", "view.fit-page",
            "view.rotate", "view.single", "view.continuous", "view.two-page", "page.first",
            "page.prev", "page.next", "page.last", "search.text", "app.palette",
            "theme.light", "theme.dark", "theme.system", "theme.toggle", "tool.organize",
            "page.rotate-cw", "page.rotate-ccw", "page.delete", "page.insert", "page.extract",
            "page.split", "file.save", "file.save-as", "edit.undo", "edit.redo",
            "annot.comment", "annot.highlight", "annot.pen", "annot.draw", "tool.comments",
            "tool.stamp", "tool.fill-sign", "app.author", "tool.combine", "tool.protect",
        ];
        for c in all() {
            assert_eq!(action(c.id).is_some(), active.contains(&c.id), "{}", c.id);
        }
        for id in ["file.save-as", "edit.undo", "edit.redo", "app.author"] {
            assert!(find(id).is_some(), "{id}");
        }
    }

    #[test]
    fn shortcut_labels() {
        assert_eq!(shortcut_label("Mod+K", true), "⌘K");
        assert_eq!(shortcut_label("Mod+K", false), "Ctrl+K");
        assert_eq!(shortcut_label("Mod+Shift+Z", true), "⇧⌘Z");
        assert_eq!(shortcut_label("Mod+Shift+Z", false), "Ctrl+Shift+Z");
        assert_eq!(shortcut_label("PageDown", true), "PageDown");
    }
}
