use chrono::{DateTime, FixedOffset};

pub struct Entry {
    pub key: String,
    pub name: String,
    pub location: String,
    pub opened_at_ms: i64,
    pub size: Option<u64>,
}

#[derive(Debug, PartialEq)]
pub enum Group {
    Today,
    Week,
    Month,
    Older,
}

const DAY_MS: i64 = 86_400_000;

pub fn group_of(opened_at_ms: i64, now_ms: i64, tz_offset_s: i32) -> Group {
    let off = tz_offset_s as i64 * 1000;
    let midnight = (now_ms + off).div_euclid(DAY_MS) * DAY_MS - off;
    let age = now_ms - opened_at_ms;
    if opened_at_ms >= midnight {
        Group::Today
    } else if age < 7 * DAY_MS {
        Group::Week
    } else if age < 30 * DAY_MS {
        Group::Month
    } else {
        Group::Older
    }
}

pub fn when_text(opened_at_ms: i64, now_ms: i64, tz_offset_s: i32) -> String {
    let tz = FixedOffset::east_opt(tz_offset_s).unwrap_or_else(|| FixedOffset::east_opt(0).unwrap());
    let Some(t) = DateTime::from_timestamp_millis(opened_at_ms) else { return String::new() };
    let fmt = if group_of(opened_at_ms, now_ms, tz_offset_s) == Group::Today { "%H:%M" } else { "%Y-%m-%d" };
    t.with_timezone(&tz).format(fmt).to_string()
}

pub fn size_text(bytes: Option<u64>) -> String {
    match bytes {
        None => String::new(),
        Some(b) if b < 1024 => format!("{b} B"),
        Some(b) if b < 1024 * 1024 => format!("{} KB", b / 1024),
        Some(b) => format!("{:.1} MB", b as f64 / (1024.0 * 1024.0)),
    }
}

pub fn filter<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let q = query.to_lowercase();
    entries.iter().filter(|e| e.name.to_lowercase().contains(&q)).collect()
}

pub fn untitled_name(existing: &[&str]) -> String {
    let taken = |n: &String| existing.contains(&n.as_str());
    let first = "Untitled.pdf".to_string();
    if !taken(&first) {
        return first;
    }
    (2..).map(|i| format!("Untitled {i}.pdf")).find(|n| !taken(n)).unwrap()
}

pub fn rows(entries: &[Entry], query: &str, now_ms: i64, tz_offset_s: i32) -> Vec<crate::RecentRow> {
    let mut hits = filter(entries, query);
    hits.sort_by(|a, b| b.opened_at_ms.cmp(&a.opened_at_ms));
    let row = |kind, name: &str| crate::RecentRow { kind, name: name.into(), ..Default::default() };
    if hits.is_empty() {
        return vec![row(2, if query.is_empty() { "No recent files" } else { "No files match" })];
    }
    let mut out = Vec::new();
    // Sorted newest first, so groups are contiguous and in order.
    for (g, title) in [(Group::Today, "Today"), (Group::Week, "Within 7 days"), (Group::Month, "Within 30 days"), (Group::Older, "Older")] {
        let start = out.len();
        for e in hits.iter().filter(|e| group_of(e.opened_at_ms, now_ms, tz_offset_s) == g) {
            out.push(crate::RecentRow {
                kind: 1,
                key: e.key.as_str().into(),
                name: e.name.as_str().into(),
                location: e.location.as_str().into(),
                when: when_text(e.opened_at_ms, now_ms, tz_offset_s).into(),
                size: size_text(e.size).into(),
            });
        }
        if out.len() > start {
            out.insert(start, row(0, title));
        }
    }
    out
}

/// The web recent list as `publish()` in index.html sends it; broken JSON gives an empty list.
pub fn parse_web_recent(json: &str) -> Vec<Entry> {
    #[derive(serde::Deserialize)]
    struct Rec {
        key: String,
        name: String,
        size: u64,
        opened_at_ms: i64,
    }
    let recs: Vec<Rec> = serde_json::from_str(json).unwrap_or_default();
    recs.into_iter()
        .map(|r| Entry { key: r.key, name: r.name, location: "Browser".into(), opened_at_ms: r.opened_at_ms, size: Some(r.size) })
        .collect()
}

pub fn local_offset_s() -> i32 {
    use chrono::Offset;
    chrono::Local::now().offset().fix().local_minus_utc()
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[cfg(test)]
mod tests {
    use super::*;
    const H: i64 = 3_600_000;
    const D: i64 = 24 * H;
    const TZ: i32 = 25_200;
    // now = 2026-12-07 10:00 WIB = 03:00 UTC
    const NOW: i64 = 1_796_612_400_000;
    fn entry(name: &str) -> Entry { entry_at(name, NOW - H) }
    fn entry_at(name: &str, t: i64) -> Entry {
        Entry { key: name.into(), name: name.into(), location: "/x".into(), opened_at_ms: t, size: None }
    }
    #[test] fn groups_by_local_midnight() {
        assert_eq!(group_of(NOW - 9 * H, NOW, TZ), Group::Today);
        assert_eq!(group_of(NOW - 11 * H, NOW, TZ), Group::Week);
        assert_eq!(group_of(NOW - 8 * D, NOW, TZ), Group::Month);
        assert_eq!(group_of(NOW - 31 * D, NOW, TZ), Group::Older);
    }
    #[test] fn when_text_today_is_time_else_date() {
        assert_eq!(when_text(NOW - H, NOW, TZ), "09:00");
        assert_eq!(when_text(NOW - 3 * D, NOW, TZ), "2026-12-04");
    }
    #[test] fn size_text_units() {
        assert_eq!(size_text(None), ""); assert_eq!(size_text(Some(900)), "900 B");
        assert_eq!(size_text(Some(43_008)), "42 KB"); assert_eq!(size_text(Some(1_363_149)), "1.3 MB");
    }
    #[test] fn filter_is_case_insensitive_unicode() {
        let e = [entry("Laporan Keuangan 2026 — final é.pdf"), entry("kontrak.pdf")];
        assert_eq!(filter(&e, "FINAL É").len(), 1); assert_eq!(filter(&e, "").len(), 2);
    }
    #[test] fn untitled_name_skips_taken() {
        assert_eq!(untitled_name(&[]), "Untitled.pdf");
        assert_eq!(untitled_name(&["Untitled.pdf", "Untitled 2.pdf"]), "Untitled 3.pdf");
    }
    #[test] fn rows_insert_headers_in_order() {
        let e = [entry_at("old.pdf", NOW - 10 * D), entry_at("a.pdf", NOW - 2 * H), entry_at("b.pdf", NOW - H)];
        let r = rows(&e, "", NOW, TZ);
        assert_eq!(r.iter().map(|x| x.kind).collect::<Vec<_>>(), [0, 1, 1, 0, 1]);
        assert_eq!(r[0].name.as_str(), "Today");
        assert_eq!(r[1].name.as_str(), "b.pdf"); // newest first
        assert_eq!(r[3].name.as_str(), "Within 30 days");
    }
    #[test] fn parse_web_recent_valid_and_broken() {
        let e = parse_web_recent(r#"[{"key":"ab","name":"a.pdf","size":10,"opened_at_ms":5},{"key":"cd","name":"b.pdf","size":20,"opened_at_ms":6}]"#);
        assert_eq!(e.len(), 2);
        assert!(e.iter().all(|x| x.location == "Browser"));
        assert_eq!((e[0].key.as_str(), e[0].name.as_str(), e[0].size, e[0].opened_at_ms), ("ab", "a.pdf", Some(10), 5));
        assert_eq!(e[1].size, Some(20));
        assert!(parse_web_recent("rusak").is_empty());
    }
    #[test] fn rows_empty_states() {
        assert_eq!(rows(&[], "", NOW, TZ)[0].name.as_str(), "No recent files");
        assert_eq!(rows(&[entry("a.pdf")], "zzz", NOW, TZ)[0].name.as_str(), "No files match");
    }
}
