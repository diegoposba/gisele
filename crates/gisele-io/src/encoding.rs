//! Alphabet des textes d'un fichier, qui ne le dit pas toujours.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

/// Les autres alphabets, comme le cyrillique, s'affichent mal s'ils ne sont pas en UTF-8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Encoding {
    Utf8,
    /// Windows et ISO 8859-1, l'Europe de l'Ouest.
    Windows,
    /// Ancien MS-DOS, l'Europe de l'Ouest.
    Dos,
}

/// Lettres de 128 à 255 pour MS-DOS, et de 128 à 159 pour Windows, qui suit ensuite Unicode.
const DOS: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜø£Ø×ƒáíóúñÑªº¿®¬½¼¡«»░▒▓│┤ÁÂÀ©╣║╗╝¢¥┐└┴┬├─┼ãÃ╚╔╩╦╠═╬¤ðÐÊËÈıÍÎÏ┘┌█▄¦Ì▀ÓßÔÒõÕµþÞÚÛÙýÝ¯´\u{ad}±‗¾¶§÷¸°¨·¹³²■\u{a0}";
const WINDOWS: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ";

impl Encoding {
    /// Celui d'un Shapefile. `text` : contenu du `.cpg`, écrit de bien des façons (« UTF-8 »,
    /// « ISO 88591 », « ANSI 1252 »). `alphabet` : numéro dans le `.dbf`, à défaut.
    pub fn declared(text: &[u8], alphabet: u8) -> Option<Self> {
        let digits = text.iter().filter(|byte| byte.is_ascii_digit());
        let digits: String = digits.map(|byte| char::from(*byte)).collect();
        match (digits.as_str(), alphabet) {
            ("8" | "65001", _) => Some(Self::Utf8),
            ("1252" | "88591" | "28591" | "885915", _) => Some(Self::Windows),
            ("850" | "437", _) => Some(Self::Dos),
            (_, 0x01 | 0x02) => Some(Self::Dos),
            (_, 0x03 | 0x57..=0x59) => Some(Self::Windows),
            _ => None,
        }
    }
}

/// Texte écrit dans un alphabet. `None` : UTF-8 s'il s'y prête, sinon Windows.
pub fn decode(encoding: Option<Encoding>, bytes: &[u8]) -> Cow<'_, str> {
    let table = match (encoding, str::from_utf8(bytes)) {
        (Some(Encoding::Utf8) | None, Ok(text)) => return text.into(),
        (Some(_), Ok(text)) if bytes.is_ascii() => return text.into(),
        // Un texte trop long a pu être coupé au milieu d'une lettre.
        (Some(Encoding::Utf8), Err(_)) => {
            let text = String::from_utf8_lossy(bytes);
            return text.trim_end_matches('\u{fffd}').to_owned().into();
        }
        (Some(Encoding::Windows) | None, _) => WINDOWS,
        (Some(Encoding::Dos), _) => DOS,
    };
    let letter = |byte: &u8| match byte.checked_sub(128) {
        Some(rank) => table.chars().nth(rank.into()),
        None => None,
    };
    let letters = bytes.iter();
    letters
        .map(|byte| letter(byte).unwrap_or(char::from(*byte)))
        .collect()
}
