use super::{AbsInfo, read_axis};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Button {
    Number(u8),
    Up,
    Down,
    Left,
    Right,
}

impl Button {
    pub fn label(self) -> String {
        match self {
            Self::Number(number) => format!("Button {number}"),
            Self::Up => "D-pad up".into(),
            Self::Down => "D-pad down".into(),
            Self::Left => "D-pad left".into(),
            Self::Right => "D-pad right".into(),
        }
    }
}

const HAT_X: u8 = 0x10;
const HAT_Y: u8 = 0x11;
const DPAD: [(usize, Button); 4] = [
    (0x220, Button::Up),
    (0x221, Button::Down),
    (0x222, Button::Left),
    (0x223, Button::Right),
];
const KEY_COUNT: usize = 0x300;
const WORD_BITS: usize = libc::c_ulong::BITS as usize;
type KeyBitmap = [libc::c_ulong; KEY_COUNT.div_ceil(WORD_BITS)];

fn bitmap(file: &File, number: u8) -> io::Result<KeyBitmap> {
    let request = rustix::ioctl::opcode::read::<KeyBitmap>(b'E', number);
    let mut keys: KeyBitmap = [0; KEY_COUNT.div_ceil(WORD_BITS)];
    // The ioctl fills this word-aligned, zeroed key bitmap.
    let result = unsafe { libc::ioctl(file.as_raw_fd(), request as _, keys.as_mut_ptr()) };
    if result < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(keys)
}

fn set(keys: &KeyBitmap, code: usize) -> bool {
    keys[code / WORD_BITS] & (1 << (code % WORD_BITS)) != 0
}

fn numbered_button(code: usize) -> bool {
    matches!(code, 0x120..=0x13e | 0x2c0..=0x2e7)
}

fn game_button_map(keys: &KeyBitmap) -> Option<Vec<(usize, Button)>> {
    let mut mapping = Vec::new();
    let mut number = 0;
    for code in (0..KEY_COUNT).filter(|&code| set(keys, code)) {
        let button = if numbered_button(code) {
            number += 1;
            Button::Number(number)
        } else {
            // A mixed keyboard/controller interface is not a button-state source.
            DPAD.iter().find(|&(key, _)| *key == code)?.1
        };
        mapping.push((code, button));
    }
    (!mapping.is_empty()).then_some(mapping)
}

fn held_keys(file: &File) -> Option<Vec<Button>> {
    // EVIOCGBIT(EV_KEY) verifies that this input interface advertises game
    // buttons exclusively before EVIOCGKEY queries held buttons.
    let mapping = game_button_map(&bitmap(file, 0x21).ok()?)?;
    let held = bitmap(file, 0x18).ok()?;
    Some(pressed_buttons(&mapping, &held))
}

fn pressed_buttons(mapping: &[(usize, Button)], held: &KeyBitmap) -> Vec<Button> {
    mapping
        .iter()
        .filter_map(|&(code, button)| set(held, code).then_some(button))
        .collect()
}

fn add_hat(
    buttons: &mut Option<Vec<Button>>,
    axis: Option<AbsInfo>,
    negative: Button,
    positive: Button,
) {
    let Some(axis) = axis.filter(|axis| axis.minimum == -1 && axis.maximum == 1) else {
        return;
    };
    let buttons = buttons.get_or_insert_with(Vec::new);
    let direction = match axis.value {
        -1 => negative,
        1 => positive,
        _ => return,
    };
    if !buttons.contains(&direction) {
        buttons.push(direction);
    }
}

pub(super) fn read(file: &File) -> Option<Vec<Button>> {
    let mut buttons = held_keys(file);
    add_hat(
        &mut buttons,
        read_axis(file, HAT_X).ok().flatten(),
        Button::Left,
        Button::Right,
    );
    add_hat(
        &mut buttons,
        read_axis(file, HAT_Y).ok().flatten(),
        Button::Up,
        Button::Down,
    );
    buttons
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(codes: &[usize]) -> KeyBitmap {
        let mut keys = [0; KEY_COUNT.div_ceil(WORD_BITS)];
        for &code in codes {
            keys[code / WORD_BITS] |= 1 << (code % WORD_BITS);
        }
        keys
    }

    #[test]
    fn numbers_the_available_game_buttons_and_rejects_mixed_keyboard_interfaces() {
        let capabilities = keys(&[0x120, 0x125, 0x13e, 0x220, 0x2e7]);
        assert_eq!(
            game_button_map(&capabilities).unwrap(),
            [
                (0x120, Button::Number(1)),
                (0x125, Button::Number(2)),
                (0x13e, Button::Number(3)),
                (0x220, Button::Up),
                (0x2e7, Button::Number(4)),
            ]
        );
        assert!(game_button_map(&keys(&[0x120, 30])).is_none());
        assert!(game_button_map(&keys(&[0x120, 0x110])).is_none());
        assert!(game_button_map(&keys(&[])).is_none());
    }

    fn hat(value: i32) -> AbsInfo {
        AbsInfo {
            value,
            minimum: -1,
            maximum: 1,
            fuzz: 0,
            flat: 0,
            resolution: 0,
        }
    }

    #[test]
    fn reports_only_pressed_advertised_buttons_and_clears_them_on_release() {
        let map = game_button_map(&keys(&[0x120, 0x125, 0x221, 0x2e7])).unwrap();
        assert_eq!(
            pressed_buttons(&map, &keys(&[30, 0x125, 0x221, 0x2e7])),
            [Button::Number(2), Button::Down, Button::Number(3)]
        );
        assert!(pressed_buttons(&map, &keys(&[])).is_empty());
    }

    #[test]
    fn combines_hat_directions_without_duplicating_digital_buttons() {
        let mut buttons = Some(vec![Button::Up]);
        add_hat(&mut buttons, Some(hat(-1)), Button::Up, Button::Down);
        add_hat(&mut buttons, Some(hat(1)), Button::Left, Button::Right);
        assert_eq!(buttons, Some(vec![Button::Up, Button::Right]));

        let mut centered = None;
        add_hat(&mut centered, Some(hat(0)), Button::Left, Button::Right);
        assert_eq!(centered, Some(Vec::new()));
    }
}
