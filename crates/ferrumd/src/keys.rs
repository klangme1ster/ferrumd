//! What the modifier keys mean and how shortcuts are called, which differs on macOS.

use winit::keyboard::{Key, ModifiersState, NamedKey};

/// Whether the keys work as is usual on a Mac.
pub const MAC: bool = cfg!(target_os = "macos");

/// The modifier keys that are held, read in the way of one system.
#[derive(Debug, Clone, Copy)]
pub struct Held {
    modifiers: ModifiersState,
    mac: bool,
}

impl Held {
    /// Reads them in the way of the system the program was built for.
    pub fn new(modifiers: ModifiersState) -> Held {
        Held {
            modifiers,
            mac: MAC,
        }
    }

    /// The key for shortcuts: Cmd on a Mac, otherwise Ctrl.
    pub fn command(self) -> bool {
        if self.mac {
            self.modifiers.super_key() && !self.modifiers.control_key()
        } else {
            // Ctrl+Alt is AltGr on Windows: that types characters and is no shortcut.
            self.modifiers.control_key() && !self.modifiers.alt_key()
        }
    }

    /// The key that switches tabs together with Tab: Ctrl everywhere, as the system has Cmd+Tab.
    pub fn tabs(self) -> bool {
        self.modifiers.control_key() && !self.modifiers.alt_key()
    }

    /// The keys for the options of the find bar: Alt, on a Mac Cmd+Option.
    pub fn option(self) -> bool {
        if self.mac {
            self.command() && self.modifiers.alt_key()
        } else {
            self.modifiers.alt_key() && !self.modifiers.control_key()
        }
    }

    /// Whether a key types its character. AltGr and the Option key of a Mac are part of typing.
    pub fn types(self) -> bool {
        if self.mac {
            !self.modifiers.super_key() && !self.modifiers.control_key()
        } else {
            self.modifiers.control_key() == self.modifiers.alt_key()
        }
    }

    /// A key as the text fields and views know it, and whether it takes the larger step (words
    /// instead of characters, the text instead of the line) or is a shortcut.
    ///
    /// The way back to where a link was followed becomes `BrowserBack`, in the formatted text
    /// only; `writing` tells whether that is being edited.
    pub fn read(self, key: &Key, formatted: bool, writing: bool) -> (Key, bool) {
        let command = self.command();
        let Key::Named(name) = *key else {
            return (key.clone(), command);
        };
        let alt = self.modifiers.alt_key();
        let reading = formatted && !writing;
        let back = if self.mac {
            reading && command
        } else {
            formatted && alt
        };
        let (name, large) = match name {
            NamedKey::ArrowLeft if back => (NamedKey::BrowserBack, false),
            _ if !self.mac => (name, command),
            NamedKey::ArrowLeft if command => (NamedKey::Home, false),
            NamedKey::ArrowRight if command && !reading => (NamedKey::End, false),
            NamedKey::ArrowUp if command => (NamedKey::Home, !reading),
            NamedKey::ArrowDown if command => (NamedKey::End, !reading),
            _ => (name, command || alt),
        };
        (Key::Named(name), large)
    }
}

/// How shortcuts are called on a Mac, replaced in this order.
const MAC_NAMES: [(&str, &str); 12] = [
    ("Ctrl+H", "Cmd+Option+F"),
    ("Ctrl+Y", "Cmd+Shift+Z"),
    ("Alt+Left", "Cmd+Left"),
    ("Alt+", "Cmd+Option+"),
    ("Shift+F3", "Cmd+Shift+G"),
    ("F3", "Cmd+G"),
    ("Ctrl", "Cmd"),
    ("Cmd+Tab", "Ctrl+Tab"),
    ("Cmd+Shift+Tab", "Ctrl+Shift+Tab"),
    ("Cmd+wheel", "Cmd+scrolling"),
    ("Cmd+Page", "Ctrl+Page"),
    ("hold `Cmd` to", "hold `Ctrl` to"),
];

/// A text of the program with the shortcuts in it called as on this system.
pub fn shown(text: &str) -> String {
    if MAC {
        mac_names(text)
    } else {
        text.to_owned()
    }
}

/// A text with the shortcuts in it called as on a Mac.
fn mac_names(text: &str) -> String {
    MAC_NAMES
        .iter()
        .fold(text.to_owned(), |text, (from, to)| text.replace(from, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUPER: ModifiersState = ModifiersState::SUPER;
    const CONTROL: ModifiersState = ModifiersState::CONTROL;
    const ALT: ModifiersState = ModifiersState::ALT;

    fn mac(modifiers: ModifiersState) -> Held {
        Held {
            modifiers,
            mac: true,
        }
    }

    fn other(modifiers: ModifiersState) -> Held {
        Held {
            modifiers,
            mac: false,
        }
    }

    #[test]
    fn option_types_on_a_mac_and_altgr_elsewhere() {
        assert!(mac(ALT).types() && !mac(SUPER).types() && !mac(CONTROL).types());
        assert!(other(ALT | CONTROL).types() && !other(ALT).types() && !other(CONTROL).types());
        assert!(mac(SUPER).command() && !mac(CONTROL).command());
        assert!(other(CONTROL).command() && !other(ALT | CONTROL).command());
        assert!(mac(SUPER | ALT).option() && !mac(ALT).option());
        assert!(other(ALT).option() && !other(ALT | CONTROL).option());
    }

    #[test]
    fn arrows_move_as_usual_on_each_system() {
        let left = Key::Named(NamedKey::ArrowLeft);
        let up = Key::Named(NamedKey::ArrowUp);
        let named = |name, large| (Key::Named(name), large);
        // In a text: words, line and whole text.
        assert_eq!(mac(ALT).read(&left, true, true), (left.clone(), true));
        assert_eq!(
            mac(SUPER).read(&left, true, true),
            named(NamedKey::Home, false)
        );
        assert_eq!(
            mac(SUPER).read(&up, false, false),
            named(NamedKey::Home, true)
        );
        assert_eq!(
            other(CONTROL).read(&left, false, false),
            (left.clone(), true)
        );
        // Back to where a link was followed.
        let back = named(NamedKey::BrowserBack, false);
        assert_eq!(mac(SUPER).read(&left, true, false), back);
        assert_eq!(other(ALT).read(&left, true, true), back);
        assert_eq!(other(ALT).read(&left, false, false), (left, false));
    }

    #[test]
    fn shortcuts_have_their_mac_names() {
        let text = "Ctrl+S, Ctrl+Shift+O, Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+H, Shift+F3, F3, Alt+C";
        let mac = "Cmd+S, Cmd+Shift+O, Ctrl+Tab, Ctrl+Shift+Tab, Cmd+Option+F, Cmd+Shift+G, Cmd+G, \
                   Cmd+Option+C";
        assert_eq!(mac_names(text), mac);
    }
}
