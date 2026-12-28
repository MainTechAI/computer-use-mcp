//! Find the key for a character in an X11 keyboard map.
use super::{Stroke, keys};
use xkeysym::Keysym;

const SHIFT: u16 = 1;
const LEVEL3: u16 = 1 << 7; // Mod5, where X layouts put AltGr.
const LEVEL3_SHIFT: u32 = 0xfe03;

/// The levels of a key and the modifiers that select them.
pub struct KeyType(pub Vec<(u16, u8)>);

pub struct KeySyms {
    pub types: [u8; 4],
    pub group_info: u8,
    pub width: u8,
    pub syms: Vec<u32>,
}

pub struct Keymap {
    pub first: u8,
    pub keys: Vec<KeySyms>,
    pub types: Vec<KeyType>,
    pub group: u8,
}

impl Keymap {
    /// A key with fewer layouts than the active one wraps, clamps or redirects.
    fn group(&self, key: &KeySyms) -> Option<usize> {
        let count = key.group_info & 0x0f;
        Some(match (key.group_info & 0xc0, self.group) {
            _ if count == 0 => return None,
            (_, group) if group < count => group,
            (0x40, _) => count - 1,
            (0x80, _) => Some((key.group_info >> 4) & 3).filter(|g| *g < count)?,
            (_, group) => group % count,
        } as usize)
    }

    fn level(&self, key: &KeySyms, group: usize, level: usize) -> Option<u32> {
        let width = usize::from(key.width);
        let sym = key.syms.get(group * width + level)?;
        (level < width).then_some(*sym)
    }

    fn has_alt_gr(&self) -> bool {
        self.keys.iter().zip(self.first..).any(|(key, code)| {
            key_of(code) == Some(keys::ALT_GR)
                && self
                    .group(key)
                    .is_some_and(|g| self.level(key, g, 0) == Some(LEVEL3_SHIFT))
        })
    }

    pub fn stroke(&self, c: char) -> Option<Stroke> {
        let alt_gr = self.has_alt_gr();
        // Prefer the fewest modifiers.
        [0, SHIFT, LEVEL3, SHIFT | LEVEL3]
            .into_iter()
            .filter(|mods| alt_gr || mods & LEVEL3 == 0)
            .find_map(|mods| {
                let mut keys = self.keys.iter().zip(self.first..);
                keys.find_map(|(key, code)| {
                    let group = self.group(key)?;
                    let kind = self.types.get(usize::from(key.types[group]))?;
                    let level = kind.0.iter().find(|(mask, _)| *mask == mods);
                    let level = match level {
                        Some((_, level)) => usize::from(*level),
                        None if mods == 0 => 0,
                        None => return None,
                    };
                    let sym = Keysym::new(self.level(key, group, level)?);
                    (!sym.is_keypad_key() && sym.key_char() == Some(c)).then_some(Stroke {
                        key: key_of(code)?,
                        shift: mods & SHIFT != 0,
                        alt_gr: mods & LEVEL3 != 0,
                    })
                })
            })
    }
}

/// X key codes are Linux key codes plus eight.
fn key_of(code: u8) -> Option<keys::Key> {
    keys::from_code(u16::from(code).checked_sub(8)?)
}
