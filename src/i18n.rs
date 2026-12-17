//! Built-in localization layer backed by compile-time embedded TOML files.

use std::collections::HashMap;

const EN_LOCALE: &str = include_str!("../locales/en.toml");
const RU_LOCALE: &str = include_str!("../locales/ru.toml");

/// Supported UI languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    #[default]
    En,
    Ru,
}

impl Language {
    /// Returns the short language code (`en`, `ru`).
    #[allow(dead_code)]
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ru => "ru",
        }
    }
}

/// Lightweight translation table with automatic English fallback.
#[derive(Debug, Clone)]
pub struct I18n {
    language: Language,
    active: HashMap<String, String>,
    fallback: HashMap<String, String>,
}

impl Default for I18n {
    fn default() -> Self {
        Self::new(Language::default())
    }
}

impl I18n {
    /// Creates an [`I18n`] instance for the requested language.
    #[must_use]
    pub fn new(language: Language) -> Self {
        let fallback = parse_locale(EN_LOCALE);
        let active = match language {
            Language::En => fallback.clone(),
            Language::Ru => parse_locale(RU_LOCALE),
        };
        Self {
            language,
            active,
            fallback,
        }
    }

    /// Returns the currently active language.
    #[must_use]
    pub const fn language(&self) -> Language {
        self.language
    }

    /// Switches the active language at runtime.
    pub fn set_language(&mut self, language: Language) {
        if self.language != language {
            self.language = language;
            self.active = match language {
                Language::En => self.fallback.clone(),
                Language::Ru => parse_locale(RU_LOCALE),
            };
        }
    }

    /// Looks up a dotted translation key (e.g., `"topbar.new_step"`), falling back to English.
    #[must_use]
    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.active
            .get(key)
            .or_else(|| self.fallback.get(key))
            .map_or(key, String::as_str)
    }
}

fn parse_locale(source: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(value) = toml::from_str::<toml::Value>(source) else {
        return map;
    };
    flatten_toml("", &value, &mut map);
    map
}

fn flatten_toml(prefix: &str, value: &toml::Value, out: &mut HashMap<String, String>) {
    match value {
        toml::Value::Table(table) => {
            for (k, v) in table {
                let next_key = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten_toml(&next_key, v, out);
            }
        }
        toml::Value::String(text) => {
            out.insert(prefix.to_owned(), text.clone());
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_and_russian_keys_resolve() {
        let en = I18n::new(Language::En);
        assert_eq!(en.t("topbar.new_step"), "New STEP");

        let ru = I18n::new(Language::Ru);
        assert_eq!(ru.t("topbar.new_step"), "Новый STEP");
    }

    #[test]
    fn missing_key_returns_key_itself() {
        let i18n = I18n::new(Language::Ru);
        assert_eq!(i18n.t("nonexistent.key"), "nonexistent.key");
    }
}
