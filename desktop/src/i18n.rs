//! One catalog for both desktop processes. Only startup and the tray poll
//! read preferences, so rendering and tests never depend on filesystem I/O.
use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub use rust_i18n::{locale, replace_patterns};

/// Keep the rust-i18n catalog in this crate, even for calls from the GUI
/// and tray binaries. Accept only literal keys so CI can check every call.
#[macro_export]
macro_rules! t {
    ($key:literal $(,)?) => {
        $crate::i18n::message($key).into_owned()
    };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::replace_patterns(
            &$crate::i18n::message($key),
            &[$(stringify!($name)),+],
            &[$(format!("{}", $value)),+],
        )
    };
}

#[doc(hidden)]
pub fn message(key: &'static str) -> Cow<'static, str> {
    rust_i18n::t!(key)
}

/// Sorted by language tag, with each language named in its own language.
pub fn languages() -> &'static [(String, String)] {
    static LANGUAGES: LazyLock<Vec<(String, String)>> = LazyLock::new(|| {
        rust_i18n::available_locales!()
            .into_iter()
            .map(|code| {
                let name = rust_i18n::t!("language.name", locale = code.as_ref());
                (code.into_owned(), name.into_owned())
            })
            .collect()
    });
    &LANGUAGES
}

pub(crate) fn config_dir() -> Result<PathBuf, String> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "linux")]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")));
    base.filter(|path| path.is_absolute())
        .ok_or_else(|| t!("language.no_config"))
}

fn saved_language(dir: &Path) -> &'static str {
    let saved = fs::read_to_string(dir.join("language")).unwrap_or_default();
    languages()
        .iter()
        .find(|(code, _)| code == saved.trim())
        .map_or("en", |(code, _)| code.as_str())
}

/// Return true when the tray needs a redraw even if battery state is unchanged.
pub fn reload() -> bool {
    if languages().len() == 1 {
        return false;
    }
    let code = config_dir().map_or("en", |dir| saved_language(&dir.join("hp-charge-limit-rs")));
    if code == &*locale() {
        return false;
    }
    rust_i18n::set_locale(code);
    true
}

fn save(dir: &Path, code: &str) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join("language"), code)
}

pub fn select(code: &str) -> Result<(), String> {
    save(&config_dir()?.join("hp-charge-limit-rs"), code)
        .map_err(|error| t!("language.save_error", error = error))?;
    rust_i18n::set_locale(code);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_are_per_user_and_unknown_languages_fall_back() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("preferences");
        assert_eq!(saved_language(&dir), "en");
        for (code, name) in languages() {
            assert!(!name.is_empty());
            save(&dir, code).unwrap();
            assert_eq!(fs::read_to_string(dir.join("language")).unwrap(), *code);
            assert_eq!(saved_language(&dir), code);
        }
        save(&dir, "unsupported").unwrap();
        assert_eq!(saved_language(&dir), "en");
    }

    #[test]
    fn missing_translations_use_english_and_preserve_parameters() {
        assert_eq!(
            rust_i18n::t!("action.charge_full", locale = "xx-TEST"),
            "Charge to full"
        );
        assert_eq!(
            t!("check.countdown", seconds = 17),
            "Next service check in 17s. Battery readings may lag."
        );
        assert_eq!(
            t!("tray.unavailable", error = "原始 %{error}"),
            "Service status unavailable: 原始 %{error}"
        );
    }
}
