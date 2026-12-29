#[cfg(not(target_os = "macos"))]
use crate::gesture::{Key, Keys};
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::*;
#[cfg(target_os = "windows")]
mod win;
#[cfg(target_os = "windows")]
pub use win::*;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(not(target_os = "macos"))]
fn classify(
    key: Key,
    cycle: bool,
    codes: [u16; 7],
    pressed: impl Fn(u16) -> bool,
    all: impl Iterator<Item = u16>,
) -> Keys {
    let trigger = codes[key as usize];
    let alt = |code| cycle && code != trigger && (code == codes[1] || code == codes[5]);
    let active = pressed(trigger);
    let option = pressed(codes[5]) || (trigger != codes[1] && pressed(codes[1]));
    Keys {
        trigger: active,
        alt: cycle && option,
        esc: pressed(codes[6]),
        other: (active || option) && all.filter(|&c| c != trigger && !alt(c)).any(pressed),
    }
}

#[cfg(not(target_os = "linux"))]
fn replaced(value: &str, start: usize, end: usize, text: &str) -> Option<String> {
    let mut chars: Vec<u16> = value.encode_utf16().collect();
    if start > end || end > chars.len() {
        return None;
    }
    chars.splice(start..end, text.encode_utf16());
    String::from_utf16(&chars).ok()
}
#[cfg(all(test, not(target_os = "linux")))]
#[test]
fn utf16_replacement() {
    assert_eq!(replaced("A🦀B", 1, 3, "two").unwrap(), "AtwoB");
    assert_eq!(replaced("A🦀B", 1, 2, "two"), None);
}
