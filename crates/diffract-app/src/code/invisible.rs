//! Characters that cannot be seen, or look like others.

use unicode_normalization::UnicodeNormalization;

/// How a character that needs attention is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Special {
    /// A space that is not the ordinary one.
    Space,
    /// Takes no room at all.
    ZeroWidth,
    /// An accent that belongs to the letter before it.
    Combining,
}

pub fn special(c: char) -> Option<Special> {
    match c {
        '\u{300}'..='\u{36f}' => Some(Special::Combining),
        '\u{a0}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}' => {
            Some(Special::Space)
        }
        '\u{ad}'
        | '\u{61c}'
        | '\u{115f}'
        | '\u{1160}'
        | '\u{180e}'
        | '\u{200b}'..='\u{200f}'
        | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{2064}'
        | '\u{2066}'..='\u{2069}'
        | '\u{3164}'
        | '\u{fe00}'..='\u{fe0f}'
        | '\u{feff}'
        | '\u{ffa0}' => Some(Special::ZeroWidth),
        _ => None,
    }
}

/// What is special about a text, one line per finding.
pub fn describe(text: &str) -> Vec<String> {
    let mut notes: Vec<String> = Vec::new();
    let mut before = None;
    for c in text.chars() {
        let code = format!("U+{:04X}", c as u32);
        let note = match special(c) {
            None => None,
            Some(Special::Combining) => {
                let letter: String = before.into_iter().chain([c]).nfc().collect();
                Some(format!(
                    "{letter} is written as a letter plus combining {code}"
                ))
            }
            Some(_) => Some(format!("{code} {}", name(c))),
        };
        notes.extend(note.filter(|note| !notes.contains(note)));
        before = Some(c);
    }
    notes
}

fn name(c: char) -> &'static str {
    match c {
        '\u{a0}' => "no-break space",
        '\u{ad}' => "soft hyphen",
        '\u{200b}' => "zero width space",
        '\u{200c}' => "zero width non-joiner",
        '\u{200d}' => "zero width joiner",
        '\u{200e}' => "left-to-right mark",
        '\u{200f}' => "right-to-left mark",
        '\u{2009}' => "thin space",
        '\u{202f}' => "narrow no-break space",
        '\u{2060}' => "word joiner",
        '\u{3000}' => "ideographic space",
        '\u{feff}' => "zero width no-break space (BOM)",
        _ => "invisible or special space",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_what_cannot_be_seen() {
        assert!(describe("plain text, łódź").is_empty());
        assert_eq!(
            describe("a\u{a0}b\u{a0}o\u{301}"),
            [
                "U+00A0 no-break space",
                "ó is written as a letter plus combining U+0301"
            ]
        );
    }
}
