//! Desktop-only localization; CLI arguments and protocol data stay unchanged.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    TraditionalChinese,
}

impl Language {
    fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::TraditionalChinese => "zh-TW",
        }
    }
}

static CHINESE: OnceLock<AtomicBool> = OnceLock::new();

fn language_path() -> Result<PathBuf, String> {
    #[cfg(windows)]
    let root = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let root = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")));
    root.filter(|path| path.is_absolute())
        .map(|path| path.join("hp-charge-limit-rs").join("language"))
        .ok_or_else(|| "The user configuration directory is unavailable.".into())
}

fn load_at(path: &Path) -> Language {
    match std::fs::read_to_string(path).ok().as_deref().map(str::trim) {
        Some("zh-TW") => Language::TraditionalChinese,
        _ => Language::English,
    }
}

fn saved_language() -> Language {
    language_path().map_or(Language::English, |path| load_at(&path))
}

pub fn language() -> Language {
    let chinese = CHINESE.get_or_init(|| {
        AtomicBool::new(saved_language() == Language::TraditionalChinese)
    });
    if chinese.load(Ordering::Relaxed) {
        Language::TraditionalChinese
    } else {
        Language::English
    }
}

/// Called by the tray poll so a dashboard change reaches the other process.
pub fn reload() {
    let selected = saved_language() == Language::TraditionalChinese;
    CHINESE.get_or_init(|| AtomicBool::new(selected)).store(selected, Ordering::Relaxed);
}

fn save_at(path: &Path, selected: Language) -> Result<(), String> {
    let parent = path.parent().ok_or("The language path has no parent directory.")?;
    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    // A tiny per-user preference file, with no elevated writes or service changes.
    std::fs::write(path, selected.code()).map_err(|error| error.to_string())
}

pub fn set_language(selected: Language) -> Result<(), String> {
    save_at(&language_path()?, selected)?;
    CHINESE.get_or_init(|| AtomicBool::new(false))
        .store(selected == Language::TraditionalChinese, Ordering::Relaxed);
    Ok(())
}

fn catalog() -> &'static HashMap<String, String> {
    static CATALOG: OnceLock<HashMap<String, String>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../locales/zh-TW.json"))
            .expect("the bundled Traditional Chinese catalog must be valid")
    })
}

/// Fixed labels can retain their static lifetime (for menus and radio groups).
pub fn t(english: &'static str) -> &'static str {
    if language() == Language::TraditionalChinese {
        catalog().get(english).map_or(english, String::as_str)
    } else {
        english
    }
}

/// Translate display text after formatting, without modifying raw protocol data.
pub fn tr(text: impl AsRef<str>) -> String {
    translate(language(), text.as_ref())
}

pub fn translate(selected: Language, text: &str) -> String {
    if selected == Language::English {
        return text.to_owned();
    }
    if let Some(translated) = catalog().get(text) {
        return translated.clone();
    }
    // Only templates with a literal prefix are eligible. This keeps arbitrary
    // logs and hardware identifiers out of generic "{}" pattern matches.
    let mut templates: Vec<_> = catalog().iter()
        .filter(|(key, _)| key.contains('{') && !key.starts_with('{'))
        .collect();
    templates.sort_by_key(|(key, _)| std::cmp::Reverse(key.find('{').unwrap_or(0)));
    for (english, translated) in templates {
        if let Some(values) = capture(english, text) {
            return fill(translated, &values);
        }
    }
    text.to_owned()
}

fn capture<'a>(template: &str, text: &'a str) -> Option<Vec<&'a str>> {
    let mut rest = text;
    let mut pattern = template;
    let mut values = Vec::new();
    while let Some(open) = pattern.find('{') {
        rest = rest.strip_prefix(&pattern[..open])?;
        let close = pattern[open..].find('}')? + open;
        pattern = &pattern[close + 1..];
        let literal_end = pattern.find('{').unwrap_or(pattern.len());
        let delimiter = &pattern[..literal_end];
        if delimiter.is_empty() && !pattern.is_empty() {
            return None; // Adjacent placeholders are intentionally unsupported.
        }
        let end = if delimiter.is_empty() { rest.len() } else { rest.find(delimiter)? };
        values.push(&rest[..end]);
        rest = &rest[end..];
    }
    (rest == pattern).then_some(values)
}

fn fill(template: &str, values: &[&str]) -> String {
    let mut rest = template;
    let mut output = String::new();
    for value in values {
        let Some(open) = rest.find('{') else { return template.to_owned(); };
        let Some(close) = rest[open..].find('}').map(|index| index + open) else {
            return template.to_owned();
        };
        output.push_str(&rest[..open]);
        // Nested known status labels are localized; arbitrary error detail stays.
        output.push_str(catalog().get(*value).map_or(*value, String::as_str));
        rest = &rest[close + 1..];
    }
    output.push_str(rest);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_preference_file_round_trip_and_unknown_language() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("preferences/language");
        assert_eq!(load_at(&path), Language::English);
        save_at(&path, Language::TraditionalChinese).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "zh-TW");
        assert_eq!(load_at(&path), Language::TraditionalChinese);
        save_at(&path, Language::English).unwrap();
        assert_eq!(load_at(&path), Language::English);
        std::fs::write(&path, "unsupported").unwrap();
        assert_eq!(load_at(&path), Language::English);
    }

    #[test]
    fn labels_templates_and_unknown_details_keep_their_data() {
        let zh = Language::TraditionalChinese;
        assert_eq!(translate(zh, "Charge to full"), "本次充至 100%");
        assert_eq!(translate(Language::English, "Charge to full"), "Charge to full");
        assert_eq!(translate(zh, "Next service check in 17s. Battery readings may lag."),
            "下次服務檢查倒數 17 秒。電池讀值可能稍有延遲。");
        assert_eq!(translate(zh, "Service status unavailable: 原始錯誤 123"),
            "無法取得服務狀態：原始錯誤 123");
        assert_eq!(translate(zh, "unrecognized device HW03041X"), "unrecognized device HW03041X");
        assert_eq!(translate(zh, ""), "");
    }

    #[test]
    fn every_catalog_template_preserves_placeholder_count() {
        for (english, translated) in catalog() {
            assert_eq!(english.matches('{').count(), translated.matches('{').count(), "{english}");
        }
    }
}
