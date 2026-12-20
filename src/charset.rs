//! The character sets that RFC 8187 ext-values may use.

use crate::tables::{ISO_8859_15_DIFF, WINDOWS_1252_HIGH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Charset {
    Utf8,
    Ascii,
    Latin1,
    Latin9,
    Windows1252,
}

impl Charset {
    /// Looks up a charset name, case-insensitively, among the supported ones.
    pub(crate) fn lookup(name: &str) -> Option<Charset> {
        let name = name.to_ascii_lowercase();
        Some(match name.as_str() {
            "utf-8" | "utf8" => Charset::Utf8,
            "us-ascii" | "ascii" | "us" | "iso646-us" | "ansi_x3.4-1968" => Charset::Ascii,
            "iso-8859-1" | "iso8859-1" | "iso_8859-1" | "latin1" | "latin-1" | "l1" | "iso-ir-100" | "cp819" => {
                Charset::Latin1
            }
            "iso-8859-15" | "iso8859-15" | "iso_8859-15" | "latin-9" | "latin9" | "l9" => Charset::Latin9,
            "windows-1252" | "cp1252" => Charset::Windows1252,
            _ => return None,
        })
    }

    /// Decodes bytes. Invalid input yields None, or U+FFFD replacements if
    /// `replace` is set.
    pub(crate) fn decode(self, data: &[u8], replace: bool) -> Option<String> {
        match self {
            Charset::Utf8 => match String::from_utf8(data.to_vec()) {
                Ok(text) => Some(text),
                Err(_) if replace => Some(String::from_utf8_lossy(data).into_owned()),
                Err(_) => None,
            },
            _ => {
                let mut out = String::with_capacity(data.len());
                for &byte in data {
                    match self.decode_byte(byte) {
                        Some(char) => out.push(char),
                        None if replace => out.push('\u{fffd}'),
                        None => return None,
                    }
                }
                Some(out)
            }
        }
    }

    fn decode_byte(self, byte: u8) -> Option<char> {
        match self {
            Charset::Utf8 => unreachable!("UTF-8 is decoded as a whole"),
            Charset::Ascii => byte.is_ascii().then_some(char::from(byte)),
            Charset::Latin1 => Some(char::from(byte)),
            Charset::Latin9 => Some(
                ISO_8859_15_DIFF
                    .iter()
                    .find(|(from, _)| *from == byte)
                    .map_or(char::from(byte), |(_, char)| *char),
            ),
            Charset::Windows1252 => match byte {
                0x80..=0x9F => Some(WINDOWS_1252_HIGH[usize::from(byte - 0x80)]).filter(|&char| char != '\u{fffd}'),
                _ => Some(char::from(byte)),
            },
        }
    }

    /// Encodes text, or returns None if a character is not representable.
    pub(crate) fn encode(self, text: &str) -> Option<Vec<u8>> {
        if self == Charset::Utf8 {
            return Some(text.as_bytes().to_vec());
        }
        text.chars().map(|char| self.encode_char(char)).collect()
    }

    fn encode_char(self, char: char) -> Option<u8> {
        // Every charset other than UTF-8 here is single-byte: search the byte.
        (0..=255u8).find(|&byte| self.decode_byte(byte) == Some(char))
    }
}
