//! A game's main menu: a column of entries in a box (the ports' rules 3
//! and 4: Continue or Resume first, New Game, Levels, the keys page,
//! the game's own entries, Quit). The port names the entries and acts on
//! the one taken; this screen moves the selection and lays the box out
//! in the rectangle the port gives (Sammy: its title's box, Quagmire:
//! under the title's rail).

use crate::{Ink, Key, Rect, Role, Theme, fit};

/// An entry of the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub label: String,
    /// Shown dim and skipped by the arrows (not available now)
    pub off: bool,
}

impl Entry {
    pub fn new(label: impl Into<String>) -> Entry {
        Entry { label: label.into(), off: false }
    }
}

/// What the player did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// The entry with this index was taken (Return, a click)
    Take(usize),
    /// Escape
    Back,
}

const ROW: i32 = 20;
const BASE: i32 = 14;
const PAD: i32 = 10;
/// A large menu's highest row (`Menu::large`).
const LARGE_ROW: i32 = 40;

#[derive(Debug, Default)]
pub struct Menu {
    pub selected: usize,
    /// Large entries: in the heading's size, the rows spread over the box
    /// (up to `LARGE_ROW` high) - for a box the game's picture gives that
    /// is much higher than the entries need (Sammy's title's sign).
    pub large: bool,
    /// Room kept free under the rows, at the box's bottom, for a line the
    /// port draws there (Sammy: "Esc: back to the games").
    pub footer: i32,
}

impl Menu {
    /// The rows' rectangles in `area` for `count` entries.
    fn rows(&self, area: Rect, count: usize, heading: bool) -> Vec<Rect> {
        let area = Rect::new(area.left, area.top, area.right, area.bottom - self.footer);
        rows(area, count, heading, if self.large { LARGE_ROW } else { ROW })
    }
}

/// The rows' height in `area`: `most`, less when the entries would not
/// fit (Quagmire's title leaves little room under its rail), at least 12.
fn row_height(area: Rect, count: usize, heading: bool, most: i32) -> i32 {
    let head = if heading { ROW + 6 } else { 0 };
    ((area.height() - 2 * PAD - head) / count.max(1) as i32).clamp(12, most)
}

/// The rows' rectangles in `area`, with room for a heading when there
/// is one: the column centred vertically.
fn rows(area: Rect, count: usize, heading: bool, most: i32) -> Vec<Rect> {
    let head = if heading { ROW + 6 } else { 0 };
    let row = row_height(area, count, heading, most);
    let height = head + count as i32 * row;
    let top = area.top + ((area.height() - height) / 2).max(PAD) + head;
    (0..count as i32).map(|k| Rect::new(area.left + PAD, top + k * row, area.right - PAD, top + (k + 1) * row)).collect()
}

/// The height of a box for `count` entries at the full row height.
pub fn height(count: usize, heading: bool) -> i32 {
    let head = if heading { ROW + 6 } else { 0 };
    head + count as i32 * ROW + 2 * PAD
}

impl Menu {
    /// Choose `entry` (as when the menu opens on Continue).
    pub fn select(&mut self, entry: usize) {
        self.selected = entry;
    }

    /// The next entry from the chosen one in `step`'s direction that is
    /// not off (round the end).
    fn moved(&self, entries: &[Entry], step: isize) -> usize {
        let n = entries.len() as isize;
        let mut k = self.selected as isize;
        for _ in 0..n {
            k = (k + step).rem_euclid(n);
            if !entries[k as usize].off {
                return k as usize;
            }
        }
        self.selected
    }

    pub fn key(&mut self, key: Key, entries: &[Entry]) -> Option<Choice> {
        if entries.is_empty() {
            return (key == Key::Back).then_some(Choice::Back);
        }
        self.selected = self.selected.min(entries.len() - 1);
        match key {
            Key::Up => self.selected = self.moved(entries, -1),
            Key::Down => self.selected = self.moved(entries, 1),
            Key::Home => self.selected = 0,
            Key::End => self.selected = entries.len() - 1,
            Key::Accept | Key::Toggle if !entries[self.selected].off => return Some(Choice::Take(self.selected)),
            Key::Back => return Some(Choice::Back),
            _ => {}
        }
        None
    }

    /// The mouse at (x, y): the entry under it is chosen, a click takes it.
    pub fn mouse(&mut self, x: i32, y: i32, click: bool, entries: &[Entry], area: Rect, heading: bool) -> Option<Choice> {
        let k = self.rows(area, entries.len(), heading).iter().position(|r| r.contains(x, y))?;
        if entries[k].off {
            return None;
        }
        self.selected = k;
        click.then_some(Choice::Take(k))
    }

    /// The box over all of `area` (the port draws what is behind it
    /// first), the heading and the entries centred.
    pub fn draw<T: Theme>(&self, theme: &T, surface: &mut T::Surface, area: Rect, heading: Option<&str>, entries: &[Entry]) -> Vec<T::Text> {
        let mut texts = Vec::new();
        theme.panel(surface, area);
        let rects = self.rows(area, entries.len(), heading.is_some());
        // a large menu's entries in the heading's size
        let role = if self.large { Role::Heading } else { Role::Row };
        let room = (area.width() - 2 * PAD - 8) as f32;
        if let (Some(h), Some(first)) = (heading, rects.first()) {
            let w = theme.width(Role::Heading, h);
            texts.push(theme.text((area.left + area.right) as f32 / 2.0 - w / 2.0, (first.top - 10) as f32, Role::Heading, Ink::Accent, h));
        }
        for (k, (entry, rect)) in entries.iter().zip(&rects).enumerate() {
            let chosen = k == self.selected;
            if chosen {
                theme.highlight(surface, *rect);
            }
            let ink = if chosen {
                Ink::Chosen
            } else if entry.off {
                Ink::Dim
            } else {
                Ink::Normal
            };
            let label = fit(theme, role, &entry.label, room);
            let w = theme.width(role, &label);
            // the baseline as at the full height (BASE in ROW), less in a
            // lower row; in a large row as far below its middle
            let base = if self.large { rect.top + rect.height() / 2 + BASE - ROW / 2 + 2 } else { rect.top + BASE - (ROW - rect.height()) / 2 };
            texts.push(theme.text((rect.left + rect.right) as f32 / 2.0 - w / 2.0, base as f32, role, ink, &label));
        }
        texts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_theme::{Plain, Record};

    const AREA: Rect = Rect::new(192, 191, 458, 443);

    fn entries() -> Vec<Entry> {
        vec![Entry::new("New Game"), Entry { label: "Continue".into(), off: true }, Entry::new("Levels"), Entry::new("Quit")]
    }

    #[test]
    fn arrows_skip_entries_that_are_off() {
        let e = entries();
        let mut m = Menu::default();
        assert_eq!(m.key(Key::Down, &e), None);
        assert_eq!(m.selected, 2);
        m.key(Key::Down, &e);
        m.key(Key::Down, &e);
        assert_eq!(m.selected, 0, "round the end");
        m.key(Key::Up, &e);
        assert_eq!(m.selected, 3);
        assert_eq!(m.key(Key::Accept, &e), Some(Choice::Take(3)));
        assert_eq!(m.key(Key::Back, &e), Some(Choice::Back));
    }

    #[test]
    fn mouse_and_drawing_agree() {
        let e = entries();
        let mut m = Menu::default();
        let mut s = Record::default();
        let texts = m.draw(&Plain, &mut s, AREA, Some("Sammy"), &e);
        // the text of "Levels" lies in the row the mouse takes it from
        let (x, base, _, _) = texts.iter().find(|t| t.3 == "Levels").unwrap().clone();
        assert_eq!(m.mouse(x as i32 + 2, base as i32 - 4, true, &e, AREA, true), Some(Choice::Take(2)));
        // an entry that is off is not taken
        let (x, base, _, _) = texts.iter().find(|t| t.3 == "Continue").unwrap().clone();
        assert_eq!(m.mouse(x as i32 + 2, base as i32 - 4, true, &e, AREA, true), None);
        assert_eq!(m.selected, 2);
    }

    /// Entries that would not fit get lower rows, all inside the box.
    #[test]
    fn rows_shrink_to_fit() {
        let area = Rect::new(150, 236, 362, 360);
        let r = rows(area, 7, false, ROW);
        assert!(r[0].top >= area.top && r[6].bottom <= area.bottom, "{r:?}");
        assert_eq!(r[0].height(), 14);
        assert_eq!(rows(AREA, 4, false, ROW)[0].height(), ROW);
    }

    /// A large menu spreads its rows over the box (at most LARGE_ROW high),
    /// keeps the footer free, writes in the heading's size, and the mouse
    /// takes the rows it draws.
    #[test]
    fn a_large_menu_fills_its_box() {
        let e: Vec<Entry> = ["New Game", "Levels", "Options", "Help", "Quit"].into_iter().map(Entry::new).collect();
        let mut m = Menu { large: true, footer: 20, ..Menu::default() };
        let r = m.rows(AREA, 5, false);
        assert_eq!(r[0].height(), LARGE_ROW);
        assert!(r[4].bottom <= AREA.bottom - 20, "{r:?}");
        // seven entries: lower rows, still clear of the footer
        let r7 = m.rows(AREA, 7, false);
        assert_eq!(r7[0].height(), (AREA.height() - 20 - 2 * PAD) / 7);
        assert!(r7[6].bottom <= AREA.bottom - 20);
        let mut s = Record::default();
        let texts = m.draw(&Plain, &mut s, AREA, None, &e);
        let (x, base, _, _) = texts.iter().find(|t| t.3 == "Help").unwrap().clone();
        assert!(r[3].contains(x as i32, base as i32), "the baseline in its row");
        assert_eq!(m.mouse(x as i32 + 2, base as i32 - 4, true, &e, AREA, false), Some(Choice::Take(3)));
    }
}
