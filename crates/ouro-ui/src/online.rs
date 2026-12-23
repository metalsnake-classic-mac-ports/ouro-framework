//! "Get packs online...": the pack library's packs for one game (rule 8 of
//! the ports). The list of packs on the left, each marked installed or
//! with an update; the chosen one on the right: its preview, who made it,
//! its licence, size and description, and the button that installs it.
//!
//! No network here: the port fetches the index, the previews and the
//! packs (`ouro-pack`'s `online`), gives the screen the entries, and tells
//! it what it is doing ([`Online::busy`]) and how it went
//! ([`Online::message`]).

use crate::language::tr;
use crate::{Ink, Key, Mark, Rect, Role, Theme, fit};

/// Whether a pack is on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Installed {
    No,
    /// This version is installed
    Yes,
    /// An older version is installed (the one named)
    Older(String),
    /// Installed from the library, which no longer has it (the maintainer
    /// removed it): it stays installed, the player decides
    Withdrawn,
}

/// A pack of the library, as the screen shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub version: String,
    /// "Mod" or "Level pack"
    pub kind: String,
    pub authors: String,
    pub licence: String,
    /// The download's size, as text ("1.2 MB")
    pub size: String,
    pub description: String,
    pub installed: Installed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Install (or update) the pack with this id
    Install(String),
    /// Escape: back to the game library
    Close,
}

/// Where the list comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Contents {
    /// The index is being fetched
    Loading,
    /// It could not be (the reason)
    Failed(String),
    Packs(Vec<Entry>),
}

pub struct Online {
    /// The game's name, in the heading
    pub game: String,
    pub contents: Contents,
    /// What the port is doing ("Downloading Smooth Sammy: 40 %"); keys
    /// other than Escape wait while it is set
    pub busy: Option<String>,
    /// How the last thing went, in place of the keys at the bottom
    pub message: Option<String>,
    /// Where the packs come from, shown at the bottom right (the players
    /// are told the game goes online, and to where)
    pub source: String,
    selected: usize,
    first: usize,
}

const ROW: i32 = 18;
const BASE: i32 = 13;
const MARGIN: i32 = 16;
const GAP: i32 = 12;
const BUTTON: i32 = 26;
const LINE: i32 = 15;

struct Layout {
    list: Rect,
    rows: Rect,
    preview: Rect,
    /// The first line about the chosen pack (baseline)
    about: i32,
    button: Rect,
}

fn layout(screen: Rect) -> Layout {
    let body = Rect::new(screen.left + MARGIN, screen.top + MARGIN + 24, screen.right - MARGIN, screen.bottom - MARGIN - 14);
    let list_width = (body.width() - GAP) * 2 / 5;
    let list = Rect::new(body.left, body.top, body.left + list_width, body.bottom);
    let right = Rect::new(list.right + GAP, body.top, body.right, body.bottom);
    // the preview in the game's shape (4:3), leaving room for the lines and the button
    let preview_height = (right.width() * 3 / 4).min(right.height() - BUTTON - 7 * LINE - 12);
    let preview = Rect::new(right.left, right.top, right.right, right.top + preview_height);
    let button = Rect::new(right.left, right.bottom - BUTTON, right.left + 120, right.bottom);
    Layout { list, rows: list.inset(4), preview, about: preview.bottom + 16, button }
}

fn visible_rows(l: &Layout) -> usize {
    (l.rows.height() / ROW).max(1) as usize
}

/// `text` broken into lines that fit in `room`, at most `most` lines (the
/// last cut with "..." when there is more).
pub fn wrap<T: Theme + ?Sized>(theme: &T, role: Role, text: &str, room: f32, most: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let tried = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if theme.width(role, &tried) <= room || line.is_empty() {
            line = tried;
        } else {
            lines.push(std::mem::take(&mut line));
            line = word.to_string();
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.len() > most {
        let rest = lines[most - 1..].join(" ");
        lines.truncate(most - 1);
        lines.push(fit(theme, role, &format!("{rest} ..."), room));
        // fit cuts a long rest to "...": the line ends in "..." either way
    }
    lines.into_iter().map(|line| fit(theme, role, &line, room)).collect()
}

impl Online {
    pub fn new(game: &str, source: &str) -> Online {
        Online { game: game.to_string(), contents: Contents::Loading, busy: None, message: None, source: source.to_string(), selected: 0, first: 0 }
    }

    fn entries(&self) -> &[Entry] {
        match &self.contents {
            Contents::Packs(entries) => entries,
            _ => &[],
        }
    }

    /// The entries, after the index was fetched (or again after an
    /// install); the selection stays on the same pack.
    pub fn set_packs(&mut self, entries: Vec<Entry>) {
        let chosen = self.chosen().map(|entry| entry.id.clone());
        self.contents = Contents::Packs(entries);
        self.selected = chosen.and_then(|id| self.entries().iter().position(|entry| entry.id == id)).unwrap_or(0);
    }

    /// The pack chosen, if there are any.
    pub fn chosen(&self) -> Option<&Entry> {
        self.entries().get(self.selected)
    }

    fn take(&self) -> Option<Action> {
        let entry = self.chosen()?;
        matches!(entry.installed, Installed::No | Installed::Older(_)).then(|| Action::Install(entry.id.clone()))
    }

    fn scroll(&mut self, visible: usize) {
        if self.selected < self.first {
            self.first = self.selected;
        } else if self.selected >= self.first + visible {
            self.first = self.selected + 1 - visible;
        }
    }

    pub fn key(&mut self, key: Key, screen: Rect) -> Option<Action> {
        if key == Key::Back {
            return Some(Action::Close);
        }
        if self.busy.is_some() {
            return None;
        }
        self.message = None;
        let n = self.entries().len();
        if n == 0 {
            return None;
        }
        let page = visible_rows(&layout(screen));
        match key {
            Key::Up => self.selected = (self.selected + n - 1) % n,
            Key::Down => self.selected = (self.selected + 1) % n,
            Key::PageUp => self.selected = self.selected.saturating_sub(page),
            Key::PageDown => self.selected = (self.selected + page).min(n - 1),
            Key::Home => self.selected = 0,
            Key::End => self.selected = n - 1,
            Key::Accept | Key::Toggle => return self.take(),
            Key::Left | Key::Right | Key::Back => {}
        }
        self.scroll(page);
        None
    }

    /// The mouse at (x, y): the row under it is chosen; a click on the
    /// button installs.
    pub fn mouse(&mut self, x: i32, y: i32, click: bool, screen: Rect) -> Option<Action> {
        if self.busy.is_some() {
            return None;
        }
        let l = layout(screen);
        if l.rows.contains(x, y) {
            let k = self.first + ((y - l.rows.top) / ROW) as usize;
            if k < self.entries().len() {
                if k != self.selected {
                    self.message = None;
                }
                self.selected = k;
            }
            return None;
        }
        if click && l.button.contains(x, y) {
            self.message = None;
            return self.take();
        }
        None
    }

    pub fn wheel(&mut self, dy: i32, screen: Rect) {
        let visible = visible_rows(&layout(screen));
        let max = self.entries().len().saturating_sub(visible);
        self.first = (self.first as i32 - dy).clamp(0, max as i32) as usize;
    }

    /// Draw the screen; `preview` fills the preview's rectangle for the
    /// chosen pack (the port's picture of it, or nothing while it loads).
    pub fn draw<T: Theme>(&mut self, theme: &T, surface: &mut T::Surface, screen: Rect, preview: impl FnOnce(&mut T::Surface, Rect, Option<&Entry>)) -> Vec<T::Text> {
        let l = layout(screen);
        let mut texts = Vec::new();
        theme.backdrop(surface, screen);
        let heading_base = (screen.top + MARGIN + 14) as f32;
        let heading_room = (screen.width() - 2 * MARGIN) as f32;
        texts.push(theme.text(l.list.left as f32, heading_base, Role::Heading, Ink::Accent, &fit(theme, Role::Heading, &format!("{} {}", tr("Packs for", "Pakete für"), self.game), heading_room)));

        theme.panel(surface, l.list);
        let visible = visible_rows(&l);
        self.scroll(visible);
        let room = (l.rows.width() - 12) as f32;
        let empty = match &self.contents {
            Contents::Loading => Some(tr("Fetching the list ...", "Die Liste wird geholt ...").to_string()),
            Contents::Failed(reason) => Some(reason.clone()),
            Contents::Packs(entries) if entries.is_empty() => Some(tr("No packs for this game yet.", "Noch keine Pakete für dieses Spiel.").to_string()),
            Contents::Packs(_) => None,
        };
        if let Some(text) = empty {
            for (k, line) in wrap(theme, Role::Small, &text, room, 4).iter().enumerate() {
                texts.push(theme.text((l.rows.left + 6) as f32, (l.rows.top + BASE + LINE * k as i32) as f32, Role::Small, Ink::Dim, line));
            }
        }
        let entries = self.entries().to_vec();
        for (k, entry) in entries.iter().enumerate().skip(self.first).take(visible) {
            let top = l.rows.top + (k - self.first) as i32 * ROW;
            let rect = Rect::new(l.rows.left, top, l.rows.right, top + ROW);
            let chosen = k == self.selected;
            if chosen {
                theme.highlight(surface, rect);
            }
            let ink = |normal: Ink| if chosen { Ink::Chosen } else { normal };
            let (state, state_ink) = match &entry.installed {
                Installed::No => ("", Ink::Dim),
                Installed::Yes => (tr("installed", "installiert"), Ink::Dim),
                Installed::Older(_) => (tr("update", "Update"), Ink::Accent),
                Installed::Withdrawn => (tr("withdrawn", "zurückgezogen"), Ink::Dim),
            };
            let state_width = theme.width(Role::Small, state);
            let base = (top + BASE) as f32;
            // the state clear of the highlight's ends (Sammy's are pointed)
            let state_right = rect.right as f32 - 14.0;
            texts.push(theme.text((rect.left + 6) as f32, base, Role::Row, ink(Ink::Normal), &fit(theme, Role::Row, &entry.name, room - state_width - 16.0)));
            if !state.is_empty() {
                texts.push(theme.text(state_right - state_width, base, Role::Small, ink(state_ink), state));
            }
        }
        if self.first > 0 {
            theme.mark(surface, l.list.right - 16, l.rows.top - 2, Mark::MoreUp, Ink::Dim);
        }
        if self.first + visible < entries.len() {
            theme.mark(surface, l.list.right - 16, l.rows.bottom - 4, Mark::MoreDown, Ink::Dim);
        }

        // the chosen pack
        let chosen = entries.get(self.selected);
        preview(surface, l.preview, chosen);
        if let Some(entry) = chosen {
            let room = l.preview.width() as f32;
            let mut lines = vec![
                (Ink::Normal, format!("{} {}", entry.name, entry.version)),
                (Ink::Dim, format!("{} {} {}", entry.kind, tr("by", "von"), entry.authors)),
                (Ink::Dim, format!("{}, {} {}", entry.size, tr("licence", "Lizenz"), entry.licence)),
            ];
            match &entry.installed {
                Installed::Older(old) => lines.push((Ink::Accent, format!("{}: {old}", tr("Installed", "Installiert")))),
                Installed::Withdrawn => lines.push((Ink::Accent, tr("No longer in the pack library; still installed", "Nicht mehr in der Paket-Bibliothek, noch installiert").to_string())),
                _ => {}
            }
            let description_lines = 7 - lines.len();
            lines.extend(wrap(theme, Role::Small, &entry.description, room, description_lines).into_iter().map(|line| (Ink::Normal, line)));
            for (k, (ink, line)) in lines.iter().enumerate() {
                texts.push(theme.text(l.preview.left as f32, (l.about + LINE * k as i32) as f32, Role::Small, *ink, &fit(theme, Role::Small, line, room)));
            }
            let (label, active) = match entry.installed {
                Installed::No => (tr("Install", "Installieren"), true),
                Installed::Older(_) => (tr("Update", "Aktualisieren"), true),
                Installed::Yes | Installed::Withdrawn => (tr("Installed", "Installiert"), false),
            };
            let active = active && self.busy.is_none();
            theme.button(surface, l.button, active, active);
            let w = theme.width(Role::Row, label);
            let x = (l.button.left + l.button.right) as f32 / 2.0 - w / 2.0;
            let ink = if active { theme.button_ink(true, true) } else { Ink::Dim };
            texts.push(theme.text(x, (l.button.top + 17) as f32, Role::Row, ink, label));
        }

        let bottom = (screen.bottom - 8) as f32;
        let (hint, ink) = match (&self.busy, &self.message) {
            (Some(busy), _) => (format!("{busy}   {}", tr("Esc: back", "Esc: zurück")), Ink::Accent),
            (None, Some(message)) => (message.clone(), Ink::Accent),
            (None, None) => match chosen.map(|entry| &entry.installed) {
                Some(Installed::Yes | Installed::Withdrawn) => (tr("↑ ↓: choose   Esc: back", "↑ ↓: wählen   Esc: zurück").to_string(), Ink::Dim),
                Some(_) => (tr("Return: install   ↑ ↓: choose   Esc: back", "Eingabe: installieren   ↑ ↓: wählen   Esc: zurück").to_string(), Ink::Dim),
                None => (tr("Esc: back", "Esc: zurück").to_string(), Ink::Dim),
            },
        };
        let source_width = theme.width(Role::Small, &self.source);
        texts.push(theme.text(screen.right as f32 - MARGIN as f32 - source_width, bottom, Role::Small, Ink::Dim, &self.source));
        let hint_room = (screen.width() - 2 * MARGIN) as f32 - source_width - 16.0;
        texts.push(theme.text(l.list.left as f32, bottom, Role::Hint, ink, &fit(theme, Role::Hint, &hint, hint_room)));
        texts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_theme::{Plain, Record};

    const SCREEN: Rect = Rect::new(0, 0, 640, 480);

    fn entry(id: &str, installed: Installed) -> Entry {
        Entry {
            id: id.into(),
            name: format!("Pack {id}"),
            version: "1.1.0".into(),
            kind: "Mod".into(),
            authors: "Jane Doe".into(),
            licence: "CC-BY-4.0".into(),
            size: "1.2 MB".into(),
            description: "A pack with a long description that does not fit on one line of the screen, so it is wrapped.".into(),
            installed,
        }
    }

    fn texts(online: &mut Online) -> Vec<String> {
        let mut surface = Record::default();
        online.draw(&Plain, &mut surface, SCREEN, |_, _, _| {}).into_iter().map(|t| t.3).collect()
    }

    #[test]
    fn loading_failing_empty() {
        let mut online = Online::new("Sammy the Cyclebot", "github.com/x/ouro-packs");
        assert!(texts(&mut online).iter().any(|t| t.contains("Fetching")));
        assert_eq!(online.key(Key::Accept, SCREEN), None);
        online.contents = Contents::Failed("No connection to the pack library.".into());
        assert!(texts(&mut online).iter().any(|t| t.contains("No connection")));
        online.set_packs(vec![]);
        assert!(texts(&mut online).iter().any(|t| t.contains("No packs")));
        assert_eq!(online.key(Key::Back, SCREEN), Some(Action::Close));
    }

    #[test]
    fn install_update_installed() {
        let mut online = Online::new("Sammy", "source");
        online.set_packs(vec![entry("a", Installed::No), entry("b", Installed::Older("1.0.0".into())), entry("c", Installed::Yes)]);
        assert_eq!(online.key(Key::Accept, SCREEN), Some(Action::Install("a".into())));
        online.key(Key::Down, SCREEN);
        let shown = texts(&mut online);
        assert!(shown.contains(&"Update".to_string()) && shown.contains(&"Installed: 1.0.0".to_string()), "{shown:?}");
        assert_eq!(online.key(Key::Accept, SCREEN), Some(Action::Install("b".into())));
        online.key(Key::Down, SCREEN);
        assert_eq!(online.key(Key::Accept, SCREEN), None, "installed already");
        assert!(texts(&mut online).contains(&"installed".to_string()));
        // busy: only Escape
        online.busy = Some("Downloading".into());
        online.key(Key::Up, SCREEN);
        assert_eq!(online.chosen().unwrap().id, "c");
        assert_eq!(online.key(Key::Back, SCREEN), Some(Action::Close));
    }

    #[test]
    fn withdrawn_packs_are_shown_not_installed() {
        let mut online = Online::new("Sammy", "source");
        online.set_packs(vec![entry("gone", Installed::Withdrawn)]);
        assert_eq!(online.key(Key::Accept, SCREEN), None);
        let shown = texts(&mut online);
        assert!(shown.contains(&"withdrawn".to_string()), "{shown:?}");
        assert!(shown.iter().any(|t| t.starts_with("No longer in the pack library")), "{shown:?}");
    }

    #[test]
    fn the_selection_stays_on_its_pack() {
        let mut online = Online::new("Sammy", "source");
        online.set_packs(vec![entry("a", Installed::No), entry("b", Installed::No)]);
        online.key(Key::Down, SCREEN);
        online.set_packs(vec![entry("new", Installed::No), entry("a", Installed::No), entry("b", Installed::Yes)]);
        assert_eq!(online.chosen().unwrap().id, "b");
    }

    #[test]
    fn mouse_chooses_and_installs() {
        let mut online = Online::new("Sammy", "source");
        online.set_packs(vec![entry("a", Installed::No), entry("b", Installed::No)]);
        let l = layout(SCREEN);
        assert_eq!(online.mouse(l.rows.left + 10, l.rows.top + ROW + 3, true, SCREEN), None);
        assert_eq!(online.chosen().unwrap().id, "b");
        assert_eq!(online.mouse(l.button.left + 5, l.button.top + 5, true, SCREEN), Some(Action::Install("b".into())));
    }

    #[test]
    fn wraps_descriptions() {
        // 7 px a letter: 70 px are 10 letters
        assert_eq!(wrap(&Plain, Role::Small, "one two three four", 70.0, 5), ["one two", "three four"]);
        let cut = wrap(&Plain, Role::Small, "one two three four five six", 70.0, 2);
        assert_eq!(cut.len(), 2);
        assert!(cut[1].ends_with("..."), "{cut:?}");
        assert_eq!(wrap(&Plain, Role::Small, "", 70.0, 3), Vec::<String>::new());
    }
}
