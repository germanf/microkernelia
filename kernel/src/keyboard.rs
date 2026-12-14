//! Polled US-layout PS/2 input for controllers that expose translated Set 1 scancodes.
//!
//! The caller owns a `Ps2Keyboard` and polls `try_read_char` from a foreground loop.
//! This driver does not configure the controller or install an interrupt handler.

use x86_64::instructions::port::Port;

const DATA_PORT: u16 = 0x60;
const STATUS_PORT: u16 = 0x64;

pub struct Ps2Keyboard {
    left_shift: bool,
    right_shift: bool,
    caps_lock: bool,
    caps_lock_down: bool,
    extended: bool,
    pause_bytes_remaining: u8,
}

impl Ps2Keyboard {
    pub const fn new() -> Self {
        Self {
            left_shift: false,
            right_shift: false,
            caps_lock: false,
            caps_lock_down: false,
            extended: false,
            pause_bytes_remaining: 0,
        }
    }

    /// Returns the next translated character, or `None` when no key is available.
    pub fn try_read_char(&mut self) -> Option<char> {
        let mut character = None;
        while let Some(scancode) = read_scancode() {
            if let Some(ch) = self.handle_scancode(scancode) {
                character = Some(ch);
                break;
            }
        }
        character
    }

    /// Processes one translated Set 1 scancode.
    ///
    /// This is public so callers and tests can feed scancodes without accessing
    /// hardware; key-release and non-character scancodes return `None`.
    pub fn handle_scancode(&mut self, scancode: u8) -> Option<char> {
        if self.pause_bytes_remaining > 0 {
            self.pause_bytes_remaining -= 1;
            return None;
        }

        match scancode {
            0xE0 => {
                self.extended = true;
                return None;
            }
            0xE1 => {
                self.extended = false;
                self.pause_bytes_remaining = 5;
                return None;
            }
            _ => {}
        }

        if self.extended {
            self.extended = false;
            return None;
        }

        let pressed = scancode & 0x80 == 0;
        let key = scancode & 0x7F;
        match key {
            0x2A => {
                self.left_shift = pressed;
                return None;
            }
            0x36 => {
                self.right_shift = pressed;
                return None;
            }
            0x3A => {
                if pressed && !self.caps_lock_down {
                    self.caps_lock = !self.caps_lock;
                }
                self.caps_lock_down = pressed;
                return None;
            }
            _ if !pressed => return None,
            _ => {}
        }

        let shifted = self.left_shift || self.right_shift;
        if let Some(letter) = letter_for_scancode(key) {
            return Some(if self.caps_lock ^ shifted {
                letter.to_ascii_uppercase()
            } else {
                letter
            });
        }

        match key {
            0x01 => Some('\u{1b}'),
            0x02 => Some(if shifted { '!' } else { '1' }),
            0x03 => Some(if shifted { '@' } else { '2' }),
            0x04 => Some(if shifted { '#' } else { '3' }),
            0x05 => Some(if shifted { '$' } else { '4' }),
            0x06 => Some(if shifted { '%' } else { '5' }),
            0x07 => Some(if shifted { '^' } else { '6' }),
            0x08 => Some(if shifted { '&' } else { '7' }),
            0x09 => Some(if shifted { '*' } else { '8' }),
            0x0A => Some(if shifted { '(' } else { '9' }),
            0x0B => Some(if shifted { ')' } else { '0' }),
            0x0C => Some(if shifted { '_' } else { '-' }),
            0x0D => Some(if shifted { '+' } else { '=' }),
            0x0E => Some('\u{8}'),
            0x0F => Some('\t'),
            0x1A => Some(if shifted { '{' } else { '[' }),
            0x1B => Some(if shifted { '}' } else { ']' }),
            0x1C => Some('\n'),
            0x27 => Some(if shifted { ':' } else { ';' }),
            0x28 => Some(if shifted { '"' } else { '\'' }),
            0x29 => Some(if shifted { '~' } else { '`' }),
            0x2B => Some(if shifted { '|' } else { '\\' }),
            0x33 => Some(if shifted { '<' } else { ',' }),
            0x34 => Some(if shifted { '>' } else { '.' }),
            0x35 => Some(if shifted { '?' } else { '/' }),
            0x39 => Some(' '),
            _ => None,
        }
    }
}

fn read_scancode() -> Option<u8> {
    unsafe {
        let mut status_port = Port::<u8>::new(STATUS_PORT);
        let status = status_port.read();
        if status & 1 == 0 {
            return None;
        }

        let mut data_port = Port::<u8>::new(DATA_PORT);
        let scancode = data_port.read();
        if status & 0xC0 == 0 {
            Some(scancode)
        } else {
            None
        }
    }
}

fn letter_for_scancode(scancode: u8) -> Option<char> {
    match scancode {
        0x10 => Some('q'),
        0x11 => Some('w'),
        0x12 => Some('e'),
        0x13 => Some('r'),
        0x14 => Some('t'),
        0x15 => Some('y'),
        0x16 => Some('u'),
        0x17 => Some('i'),
        0x18 => Some('o'),
        0x19 => Some('p'),
        0x1E => Some('a'),
        0x1F => Some('s'),
        0x20 => Some('d'),
        0x21 => Some('f'),
        0x22 => Some('g'),
        0x23 => Some('h'),
        0x24 => Some('j'),
        0x25 => Some('k'),
        0x26 => Some('l'),
        0x2C => Some('z'),
        0x2D => Some('x'),
        0x2E => Some('c'),
        0x2F => Some('v'),
        0x30 => Some('b'),
        0x31 => Some('n'),
        0x32 => Some('m'),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::Ps2Keyboard;

    #[test]
    fn translates_letters_and_shifted_symbols() {
        let mut keyboard = Ps2Keyboard::new();
        assert_eq!(keyboard.handle_scancode(0x1E), Some('a'));
        assert_eq!(keyboard.handle_scancode(0x2A), None);
        assert_eq!(keyboard.handle_scancode(0x1E), Some('A'));
        assert_eq!(keyboard.handle_scancode(0x02), Some('!'));
        assert_eq!(keyboard.handle_scancode(0xAA), None);
        assert_eq!(keyboard.handle_scancode(0x1E), Some('a'));
    }

    #[test]
    fn caps_lock_only_changes_letter_case() {
        let mut keyboard = Ps2Keyboard::new();
        assert_eq!(keyboard.handle_scancode(0x3A), None);
        assert_eq!(keyboard.handle_scancode(0x3A), None);
        assert_eq!(keyboard.handle_scancode(0x1E), Some('A'));
        assert_eq!(keyboard.handle_scancode(0x02), Some('1'));
        assert_eq!(keyboard.handle_scancode(0xBA), None);
        assert_eq!(keyboard.handle_scancode(0x3A), None);
        assert_eq!(keyboard.handle_scancode(0x1E), Some('a'));
        assert_eq!(keyboard.handle_scancode(0xBA), None);
        assert_eq!(keyboard.handle_scancode(0x2A), None);
        assert_eq!(keyboard.handle_scancode(0x1E), Some('A'));
    }

    #[test]
    fn ignores_releases_extended_keys_and_pause_sequence() {
        let mut keyboard = Ps2Keyboard::new();
        assert_eq!(keyboard.handle_scancode(0x9E), None);
        assert_eq!(keyboard.handle_scancode(0xE0), None);
        assert_eq!(keyboard.handle_scancode(0x48), None);
        assert_eq!(keyboard.handle_scancode(0xE1), None);
        for scancode in [0x1D, 0x45, 0xE1, 0x9D, 0xC5] {
            assert_eq!(keyboard.handle_scancode(scancode), None);
        }
        assert_eq!(keyboard.handle_scancode(0x1E), Some('a'));
    }

    #[test]
    fn translates_shell_control_keys() {
        let mut keyboard = Ps2Keyboard::new();
        assert_eq!(keyboard.handle_scancode(0x1C), Some('\n'));
        assert_eq!(keyboard.handle_scancode(0x0E), Some('\u{8}'));
        assert_eq!(keyboard.handle_scancode(0x0F), Some('\t'));
        assert_eq!(keyboard.handle_scancode(0x39), Some(' '));
    }
}
