//! The language the screens speak. The port sets it once when it starts; one that does not speaks English.
//! A text stands with its translation where it is used: `tr("Back", "Zurück")`.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    German,
}

static LANGUAGE: AtomicU8 = AtomicU8::new(Language::English as u8);

pub fn set_language(language: Language) {
    LANGUAGE.store(language as u8, Ordering::Relaxed);
}

pub fn language() -> Language {
    if LANGUAGE.load(Ordering::Relaxed) == Language::German as u8 { Language::German } else { Language::English }
}

/// The text in the language that is set.
pub fn tr(english: &'static str, german: &'static str) -> &'static str {
    match language() {
        Language::English => english,
        Language::German => german,
    }
}

impl Language {
    /// By a language code as systems give it ("de", "de_AT", "de-CH"); any other than German is English.
    pub fn of_code(code: &str) -> Language {
        let language = code.split(['_', '-', '.']).next().unwrap_or("");
        if language.eq_ignore_ascii_case("de") { Language::German } else { Language::English }
    }
}

/// The name of a key as SDL gives it, in the language that is set.
pub fn key_name(name: &str) -> String {
    const GERMAN: [(&str, &str); 25] = [
        ("Space", "Leertaste"),
        ("Return", "Eingabe"),
        ("Backspace", "Rücktaste"),
        ("Tab", "Tabulator"),
        ("CapsLock", "Feststelltaste"),
        ("Up", "Pfeil hoch"),
        ("Down", "Pfeil runter"),
        ("Left", "Pfeil links"),
        ("Right", "Pfeil rechts"),
        ("Left Shift", "Umschalt links"),
        ("Right Shift", "Umschalt rechts"),
        ("Left Ctrl", "Strg links"),
        ("Right Ctrl", "Strg rechts"),
        ("Left Alt", "Alt links"),
        ("Right Alt", "Alt rechts"),
        ("Left Option", "Option links"),
        ("Right Option", "Option rechts"),
        ("Left Command", "Befehl links"),
        ("Right Command", "Befehl rechts"),
        ("Insert", "Einfügen"),
        ("Delete", "Entfernen"),
        ("Home", "Pos1"),
        ("End", "Ende"),
        ("PageUp", "Bild auf"),
        ("PageDown", "Bild ab"),
    ];
    if language() == Language::English {
        return name.to_string();
    }
    if let Some(key) = name.strip_prefix("Keypad ") {
        return format!("Ziffernblock {}", if key == "Enter" { "Eingabe" } else { key });
    }
    GERMAN.iter().find(|(english, _)| *english == name).map_or(name, |(_, german)| german).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_only_for_german_codes() {
        assert_eq!(["de", "de_AT", "DE-ch", "de_DE.UTF-8"].map(Language::of_code), [Language::German; 4]);
        assert_eq!(["en_GB", "den", "nl", "", "C"].map(Language::of_code), [Language::English; 5]);
    }

    #[test]
    fn a_port_that_sets_nothing_speaks_english() {
        assert_eq!((tr("Back", "Zurück"), key_name("Space").as_str()), ("Back", "Space"));
    }
}
