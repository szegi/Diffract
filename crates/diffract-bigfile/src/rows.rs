//! Where rows begin and end.

/// Lines of up to this many bytes are one row.
pub(crate) const LONG_LINE: usize = 4000;

/// Longer lines are cut into pieces of at most this many bytes.
pub(crate) const PIECE: usize = 240;

/// Bytes that must follow a row's start, unless the file ends before, to
/// tell where the row ends.
pub(crate) const LOOKAHEAD: usize = LONG_LINE + 1;

/// Where the row that starts at a place ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Cut {
    /// With the line break.
    pub length: usize,
    /// The line goes on in the next row.
    pub is_cut: bool,
}

/// Cut the first row off `rest`, which is not empty. `in_long` tells that it
/// continues a long line.
pub(crate) fn first_row(rest: &[u8], in_long: bool) -> Cut {
    let window = if in_long { PIECE } else { LOOKAHEAD };
    let window = &rest[..rest.len().min(window)];
    if let Some(at) = memchr::memchr(b'\n', window) {
        return Cut {
            length: at + 1,
            is_cut: false,
        };
    }
    let is_rest_shown = rest.len() <= if in_long { PIECE } else { LONG_LINE };
    if is_rest_shown {
        return Cut {
            length: rest.len(),
            is_cut: false,
        };
    }
    let length = piece(&rest[..PIECE]);
    // Don't leave a line break alone in a row of its own.
    let line_break = match rest[length..] {
        [b'\n', ..] => 1,
        [b'\r', b'\n', ..] => 2,
        _ => 0,
    };
    Cut {
        length: length + line_break,
        is_cut: line_break == 0,
    }
}

/// How much of a full piece to keep: up to the last comma, or at least only
/// whole characters.
fn piece(bytes: &[u8]) -> usize {
    const LEAST: usize = PIECE / 2;
    if let Some(at) = memchr::memrchr(b',', &bytes[LEAST..]) {
        return LEAST + at + 1;
    }
    let is_inside_char = |b: &u8| b & 0xC0 == 0x80;
    let trailing = bytes.iter().rev().take(3).take_while(|b| is_inside_char(b));
    let continued = trailing.count();
    let lead = bytes[bytes.len() - 1 - continued];
    let expected = match lead {
        0xC0..=0xDF => 1,
        0xE0..=0xEF => 2,
        0xF0..=0xF7 => 3,
        _ => 0,
    };
    if continued < expected {
        bytes.len() - 1 - continued
    } else {
        bytes.len()
    }
}
