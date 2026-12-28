//! Keys named by their USB HID usage, which both Windows drivers report directly.

pub type Key = u8;
pub const ENTER: Key = 0x28;
pub const TAB: Key = 0x2b;
pub const SHIFT: Key = 0xe1;
pub const ALT_GR: Key = 0xe6;
/// Ctrl, Alt and Meta. With one of these a key gives a command, not a character.
pub const SHORTCUT: [Key; 3] = [0xe0, 0xe2, 0xe3];

/// Linux key codes for usages 0x04 to 0x65. For the keys that write characters
/// these are also the scan codes Windows uses.
#[rustfmt::skip]
const CODES: [u16; 0x62] = [
    30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, // A to M
    49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44, // N to Z
    2, 3, 4, 5, 6, 7, 8, 9, 10, 11,                     // 1 to 0
    28, 1, 14, 15, 57,                                  // Enter, Escape, Backspace, Tab, Space
    12, 13, 26, 27, 43, 43, 39, 40, 41, 51, 52, 53,     // Punctuation
    58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 87, 88, // Caps Lock, F1 to F12
    99, 70, 119, 110, 102, 104, 111, 107, 109,          // Print Screen to Page Down
    106, 105, 108, 103,                                 // Right, Left, Down, Up
    69, 98, 55, 74, 78, 96,                             // Num Lock and keypad operators
    79, 80, 81, 75, 76, 77, 71, 72, 73, 82, 83,         // Keypad 1 to 0 and point
    86, 127,                                            // Extra ISO key, Menu
];
const MODIFIERS: [u16; 8] = [29, 42, 56, 125, 97, 54, 100, 126];

fn usages() -> impl Iterator<Item = (Key, u16)> {
    (0x04..).zip(CODES).chain((0xe0..).zip(MODIFIERS))
}

/// The Linux key code of a key.
#[cfg_attr(windows, allow(dead_code))]
pub fn code(key: Key) -> Option<u16> {
    usages().find(|(usage, _)| *usage == key).map(|(_, c)| c)
}

pub fn from_code(code: u16) -> Option<Key> {
    usages().find(|(_, c)| *c == code).map(|(usage, _)| usage)
}

#[cfg_attr(windows, allow(dead_code))]
pub fn codes() -> impl Iterator<Item = u16> {
    usages().map(|(_, code)| code)
}

/// Where a US keyboard has a character that needs no Shift.
pub fn us(c: char) -> Option<Key> {
    const KEYS: &str = "abcdefghijklmnopqrstuvwxyz1234567890";
    const MARKS: &str = "-=[]\\";
    const MORE: &str = ";'`,./";
    [(0x04, KEYS), (0x2d, MARKS), (0x33, MORE)]
        .into_iter()
        .find_map(|(first, keys)| (first..).zip(keys.chars()).find(|(_, k)| *k == c))
        .map(|(key, _)| key)
}

/// Keys that do not depend on the layout, by the names in `keys.json`.
pub fn named(name: &str) -> Option<Key> {
    Some(match name {
        "Enter" => ENTER,
        "Escape" => 0x29,
        "Backspace" => 0x2a,
        "Tab" => TAB,
        "Space" => 0x2c,
        "CapsLock" => 0x39,
        "PrintScreen" => 0x46,
        "ScrollLock" => 0x47,
        "Pause" => 0x48,
        "Insert" => 0x49,
        "Home" => 0x4a,
        "PageUp" => 0x4b,
        "Delete" => 0x4c,
        "End" => 0x4d,
        "PageDown" => 0x4e,
        "ArrowRight" => 0x4f,
        "ArrowLeft" => 0x50,
        "ArrowDown" => 0x51,
        "ArrowUp" => 0x52,
        "NumLock" => 0x53,
        "ContextMenu" => 0x65,
        "ctrl" => 0xe0,
        "shift" => SHIFT,
        "alt" => 0xe2,
        "meta" => 0xe3,
        _ => match name.strip_prefix('F')?.parse().ok()? {
            n @ 1..=12u8 => 0x39 + n,
            _ => return None,
        },
    })
}
