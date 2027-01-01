//! Was die beiden Web-Engines unterschiedlich lösen, hinter derselben Schnittstelle.

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod imp;
#[cfg(windows)]
#[path = "windows.rs"]
mod imp;

#[cfg(windows)]
mod setup;

pub use imp::*;
#[cfg(windows)]
pub use setup::*;

/// Ein Tastenkürzel des Browsers. `key` ist ein Windows-Tastencode.
/// Freie Fläche eines Bildschirms (links, oben, Breite, Höhe), und ob er links, oben und rechts
/// wirklich endet oder ein weiterer angrenzt.
pub type Screen = ((f64, f64, f64, f64), [bool; 3]);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shortcut {
    NewTab,
    CloseTab,
    Reopen,
    /// Zwei Seiten nebeneinander an oder aus.
    Split,
    NextTab,
    PrevTab,
    Tab(usize),
    LastTab,
    Address,
    Reload,
    Back,
    Forward,
    Fullscreen,
    Settings,
    Star,
    Home,
    Claude,
    Screen,
    Downloads,
    PrivateTab,
    FindTab,
    History,
    Bookmarks,
    BookmarkBar,
    Mini,
    NewWindow,
}

pub mod key {
    pub const TAB: u32 = 0x09;
    pub const PAGE_UP: u32 = 0x21;
    pub const PAGE_DOWN: u32 = 0x22;
    pub const HOME: u32 = 0x24;
    pub const LEFT: u32 = 0x25;
    pub const RIGHT: u32 = 0x27;
    pub const F5: u32 = 0x74;
    pub const F6: u32 = 0x75;
    pub const F11: u32 = 0x7A;
    pub const COMMA: u32 = 0xBC;
}

impl Shortcut {
    pub fn from_key(code: u32, ctrl: bool, shift: bool, alt: bool) -> Option<Self> {
        let letter = char::from_u32(code).filter(char::is_ascii_alphanumeric);
        Some(match (ctrl, alt) {
            // AltGr meldet sich als Strg+Alt und darf nichts auslösen.
            (true, true) => return None,
            (true, false) => match (code, letter) {
                (key::TAB, _) if shift => Self::PrevTab,
                (key::TAB | key::PAGE_DOWN, _) => Self::NextTab,
                (key::PAGE_UP, _) => Self::PrevTab,
                (key::COMMA, _) => Self::Settings,
                (_, Some('T')) if shift => Self::Reopen,
                (_, Some('S')) if shift => Self::Split,
                (_, Some('N')) if shift => Self::PrivateTab,
                (_, Some('N')) => Self::NewWindow,
                (_, Some('A')) if shift => Self::FindTab,
                (_, Some('T')) => Self::NewTab,
                (_, Some('W')) => Self::CloseTab,
                (_, Some('L')) => Self::Address,
                (_, Some('R')) => Self::Reload,
                (_, Some('D')) if !shift => Self::Star,
                (_, Some('E')) if shift => Self::Screen,
                (_, Some('E')) => Self::Claude,
                (_, Some('J')) => Self::Downloads,
                (_, Some('H')) if !shift => Self::History,
                (_, Some('O')) if shift => Self::Bookmarks,
                (_, Some('B')) if shift => Self::BookmarkBar,
                (_, Some('M')) if shift => Self::Mini,
                (_, Some('9')) => Self::LastTab,
                (_, Some(d @ '1'..='8')) => Self::Tab(d as usize - '1' as usize),
                _ => return None,
            },
            (false, true) => match code {
                key::LEFT => Self::Back,
                key::RIGHT => Self::Forward,
                key::HOME => Self::Home,
                _ => return None,
            },
            (false, false) => match code {
                key::F5 => Self::Reload,
                key::F6 => Self::Address,
                key::F11 => Self::Fullscreen,
                _ => return None,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn altgr_types_characters() {
        assert_eq!(Shortcut::from_key('T' as u32, true, false, false), Some(Shortcut::NewTab));
        assert_eq!(Shortcut::from_key('T' as u32, true, true, false), Some(Shortcut::Reopen));
        assert_eq!(Shortcut::from_key('T' as u32, true, false, true), None);
        assert_eq!(Shortcut::from_key('T' as u32, false, false, false), None);
        assert_eq!(Shortcut::from_key('3' as u32, true, false, false), Some(Shortcut::Tab(2)));
        // 't' klein ist auf Windows der Code von F5.
        assert_eq!(Shortcut::from_key(key::F5, false, false, false), Some(Shortcut::Reload));
    }
}
