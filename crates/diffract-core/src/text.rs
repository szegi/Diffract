//! Text helpers: spotting differences made of invisible characters or
//! Unicode composition, and describing number and date deltas.

use std::collections::BTreeMap;

use crate::unitab::{DECOMPOSE, MARK_NAMES};

/// Characters that render as (or like) nothing or a plain space.
fn invisible_name(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{00A0}' => "no-break space",
        '\u{00AD}' => "soft hyphen",
        '\u{034F}' => "combining grapheme joiner",
        '\u{061C}' => "arabic letter mark",
        '\u{115F}' | '\u{1160}' => "hangul filler",
        '\u{180E}' => "mongolian vowel separator",
        '\u{2000}' => "en quad",
        '\u{2001}' => "em quad",
        '\u{2002}' => "en space",
        '\u{2003}' => "em space",
        '\u{2004}' => "three-per-em space",
        '\u{2005}' => "four-per-em space",
        '\u{2006}' => "six-per-em space",
        '\u{2007}' => "figure space",
        '\u{2008}' => "punctuation space",
        '\u{2009}' => "thin space",
        '\u{200A}' => "hair space",
        '\u{200B}' => "zero width space",
        '\u{200C}' => "zero width non-joiner",
        '\u{200D}' => "zero width joiner",
        '\u{200E}' => "left-to-right mark",
        '\u{200F}' => "right-to-left mark",
        '\u{2028}' => "line separator",
        '\u{2029}' => "paragraph separator",
        '\u{202A}' => "left-to-right embedding",
        '\u{202B}' => "right-to-left embedding",
        '\u{202C}' => "pop directional formatting",
        '\u{202D}' => "left-to-right override",
        '\u{202E}' => "right-to-left override",
        '\u{202F}' => "narrow no-break space",
        '\u{205F}' => "medium mathematical space",
        '\u{2060}' => "word joiner",
        '\u{2061}'..='\u{2064}' => "invisible operator",
        '\u{2066}'..='\u{2069}' => "directional isolate",
        '\u{3000}' => "ideographic space",
        '\u{3164}' => "hangul filler",
        '\u{FE00}'..='\u{FE0F}' => "variation selector",
        '\u{FEFF}' => "zero width no-break space (BOM)",
        '\u{FFA0}' => "halfwidth hangul filler",
        _ => return None,
    })
}

fn is_spacelike(c: char) -> bool {
    matches!(
        c,
        '\u{00A0}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

fn mark_name(c: char) -> Option<&'static str> {
    let cp = c as u32;
    MARK_NAMES.iter().find(|(m, _)| *m == cp).map(|(_, n)| *n)
}

fn decompose_char(c: char) -> Option<&'static str> {
    if (c as u32) < 0xC0 {
        return None;
    }
    DECOMPOSE
        .binary_search_by(|(k, _)| k.cmp(&c))
        .ok()
        .map(|i| DECOMPOSE[i].1)
}

/// The text with Latin letters decomposed, invisible characters removed and
/// space-like characters turned into plain spaces. Two strings with the same
/// fold look the same on screen.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if is_spacelike(c) {
            out.push(' ');
        } else if invisible_name(c).is_some() {
            continue;
        } else if let Some(d) = decompose_char(c) {
            out.push_str(d);
        } else {
            out.push(c);
        }
    }
    out
}

/// Cheap check: does `s` contain anything `fold` would change?
pub fn needs_fold(s: &str) -> bool {
    s.chars().any(|c| {
        (c as u32) >= 0xA0
            && (invisible_name(c).is_some()
                || is_spacelike(c)
                || decompose_char(c).is_some()
                || mark_name(c).is_some())
    })
}

fn describe(s: &str) -> BTreeMap<String, usize> {
    let mut found: BTreeMap<String, usize> = BTreeMap::new();
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if let Some(name) = invisible_name(c) {
            *found
                .entry(format!("U+{:04X} {}", c as u32, name))
                .or_insert(0) += 1;
        } else if let Some(name) = mark_name(c) {
            let base = if i > 0 { chars[i - 1] } else { ' ' };
            *found
                .entry(format!(
                    "{}{} written as {} + U+{:04X} {}",
                    base, c, base, c as u32, name
                ))
                .or_insert(0) += 1;
        }
    }
    found
}

/// When `a` and `b` differ only by invisible characters or by how accented
/// letters are composed, explain how. Returns `None` for real differences.
pub fn invisible_report(a: &str, b: &str) -> Option<Vec<String>> {
    if a == b || !(needs_fold(a) || needs_fold(b)) || fold(a) != fold(b) {
        return None;
    }
    let mut notes = Vec::new();
    let (da, db) = (describe(a), describe(b));
    for (side, d, other) in [("Original", &da, &db), ("Modified", &db, &da)] {
        for (what, n) in d {
            let extra = n.saturating_sub(*other.get(what).unwrap_or(&0));
            if extra > 0 {
                let times = if extra > 1 {
                    format!(" ×{}", extra)
                } else {
                    String::new()
                };
                notes.push(format!("{}: {}{}", side, what, times));
            }
        }
    }
    // Composed letters on one side that the other spells with marks.
    let composed: Vec<char> = a
        .chars()
        .chain(b.chars())
        .filter(|c| decompose_char(*c).is_some())
        .collect();
    if notes.iter().any(|n| n.contains("written as")) {
        let mut shown: Vec<char> = Vec::new();
        for c in composed {
            if !shown.contains(&c) {
                shown.push(c);
            }
        }
        if !shown.is_empty() {
            let list: Vec<String> = shown
                .iter()
                .take(6)
                .map(|c| format!("{} U+{:04X}", c, *c as u32))
                .collect();
            notes.push(format!(
                "The other side uses single characters: {}",
                list.join(", ")
            ));
        }
    }
    if notes.is_empty() {
        notes.push("Space-like characters differ".into());
    }
    Some(notes)
}

// ---------------------------------------------------------------------------
// Deltas
// ---------------------------------------------------------------------------

fn trim_float(v: f64, decimals: usize) -> String {
    let s = format!("{:.*}", decimals, v);
    if s.contains('.') {
        let t = s.trim_end_matches('0').trim_end_matches('.');
        if t == "-0" {
            "0".into()
        } else {
            t.to_string()
        }
    } else {
        s
    }
}

fn signed(v: f64, decimals: usize) -> String {
    let s = trim_float(v.abs(), decimals);
    if v > 0.0 {
        format!("+{}", s)
    } else if v < 0.0 {
        format!("−{}", s)
    } else {
        s
    }
}

/// "+6.5, +20%" for a number change.
pub fn number_delta(old: f64, new: f64) -> Option<String> {
    if !old.is_finite() || !new.is_finite() || old == new {
        return None;
    }
    let d = new - old;
    // Enough decimals to show the change, no float noise.
    let mag = d.abs();
    let decimals = if mag >= 1.0 {
        6
    } else {
        ((-mag.log10()).ceil() as usize + 4).min(15)
    };
    let mut s = signed(d, decimals);
    if !s.contains(|c: char| ('1'..='9').contains(&c)) {
        return None; // smaller than can be shown
    }
    if old != 0.0 {
        let pct = d / old.abs() * 100.0;
        let p = if pct.abs() >= 10.0 {
            signed(pct.round(), 0)
        } else {
            signed(pct, 1)
        };
        if p.ends_with('0') && !p.contains(|c: char| ('1'..='9').contains(&c)) {
            return Some(s); // "+0%" says nothing
        }
        s.push_str(&format!(", {}%", p));
    }
    Some(s)
}

/// "+2 days 4 h" for a change between two dates (in seconds).
pub fn duration_delta(old: f64, new: f64) -> Option<String> {
    let d = new - old;
    if d == 0.0 || !d.is_finite() {
        return None;
    }
    let sign = if d > 0.0 { "+" } else { "−" };
    let mut rest = d.abs().round() as u64;
    if rest == 0 {
        return Some(format!("{}{} s", sign, trim_float(d.abs(), 3)));
    }
    let units: [(u64, &str, &str); 4] = [
        (86_400, "day", "days"),
        (3_600, "h", "h"),
        (60, "min", "min"),
        (1, "s", "s"),
    ];
    let mut parts = Vec::new();
    for (size, one, many) in units {
        if rest >= size {
            let n = rest / size;
            rest %= size;
            parts.push(format!("{} {}", n, if n == 1 { one } else { many }));
        }
        if parts.len() == 2 {
            break;
        }
    }
    Some(format!("{}{}", sign, parts.join(" ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_invisible_only_differences() {
        // NFC "ó" vs "o" + combining acute.
        let r = invisible_report("Kraków", "Krako\u{301}w").unwrap();
        assert!(
            r.iter()
                .any(|n| n.contains("U+0301") && n.starts_with("Modified")),
            "{:?}",
            r
        );
        let r = invisible_report("a b", "a\u{00A0}b").unwrap();
        assert_eq!(r, vec!["Modified: U+00A0 no-break space".to_string()]);
        let r = invisible_report("abc", "a\u{200B}bc\u{200B}").unwrap();
        assert_eq!(r, vec!["Modified: U+200B zero width space ×2".to_string()]);
        assert!(invisible_report("abc", "abd").is_none());
        assert!(invisible_report("Kraków", "Krakow").is_none());
        assert!(invisible_report("same", "same").is_none());
        assert_eq!(fold("Zażółć"), fold("Zaz\u{307}o\u{301}\u{142}c\u{301}"));
    }

    #[test]
    fn deltas() {
        assert_eq!(number_delta(32.5, 39.0).unwrap(), "+6.5, +20%");
        assert_eq!(number_delta(4.0, 6.0).unwrap(), "+2, +50%");
        assert_eq!(number_delta(0.1, 0.3).unwrap(), "+0.2, +200%");
        assert_eq!(number_delta(10.0, 9.5).unwrap(), "−0.5, −5%");
        assert_eq!(number_delta(100.0, 101.5).unwrap(), "+1.5, +1.5%");
        assert_eq!(number_delta(0.0, 5.0).unwrap(), "+5");
        assert!(number_delta(1.0, 1.0).is_none());
        assert_eq!(number_delta(100000.0, 100001.0).unwrap(), "+1");
        assert_eq!(
            duration_delta(0.0, 2.0 * 86400.0 + 4.0 * 3600.0 + 59.0).unwrap(),
            "+2 days 4 h"
        );
        assert_eq!(duration_delta(3600.0, 0.0).unwrap(), "−1 h");
        assert_eq!(duration_delta(0.0, 90.0).unwrap(), "+1 min 30 s");
        assert_eq!(duration_delta(0.0, 86400.0 + 30.0).unwrap(), "+1 day 30 s");
    }
}
