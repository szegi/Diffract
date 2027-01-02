//! Reading files, and running work that recurses deeply.

/// Run `f` on a thread with a large stack (deeply nested documents recurse).
/// A panic becomes an error instead of taking the caller down.
pub fn with_big_stack<T: Send>(f: impl FnOnce() -> T + Send) -> Result<T, String> {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .name("diffract-worker".into())
            .stack_size(256 * 1024 * 1024)
            .spawn_scoped(s, f)
            .map_err(|e| format!("could not start worker: {}", e))?
            .join()
            .map_err(|_| "the comparison failed unexpectedly".to_string())
    })
}

/// How the text of a file is stored.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Encoding {
    #[default]
    Utf8,
    /// UTF-8 that starts with a byte order mark.
    Utf8Marked,
    Utf16LittleEndian,
    Utf16BigEndian,
}

const UTF8_MARK: &[u8] = &[0xEF, 0xBB, 0xBF];
const LITTLE_ENDIAN_MARK: &[u8] = &[0xFF, 0xFE];
const BIG_ENDIAN_MARK: &[u8] = &[0xFE, 0xFF];

/// The text of a file: UTF-8 or UTF-16 (with a byte order mark). Anything
/// else is refused rather than guessed, because a wrong guess would change
/// the data.
pub fn decode_text(mut bytes: Vec<u8>) -> Result<(String, Encoding), String> {
    if let Some(rest) = bytes.strip_prefix(LITTLE_ENDIAN_MARK) {
        return Ok((
            utf16(rest, u16::from_le_bytes)?,
            Encoding::Utf16LittleEndian,
        ));
    }
    if let Some(rest) = bytes.strip_prefix(BIG_ENDIAN_MARK) {
        return Ok((utf16(rest, u16::from_be_bytes)?, Encoding::Utf16BigEndian));
    }
    let encoding = if bytes.starts_with(UTF8_MARK) {
        bytes.drain(..UTF8_MARK.len());
        Encoding::Utf8Marked
    } else {
        Encoding::Utf8
    };
    let text = String::from_utf8(bytes).map_err(|e| {
        let at = e.utf8_error().valid_up_to();
        let line = e.as_bytes()[..at].iter().filter(|b| **b == b'\n').count() + 1;
        format!("it is not UTF-8 text (first problem on line {line}). Save it as UTF-8 and open it again")
    })?;
    // UTF-16 without a mark passes for UTF-8 when it is only ASCII.
    if text.contains('\0') {
        return Err("it is not UTF-8 text, but perhaps UTF-16 without a byte order mark. Save it as UTF-8 and open it again".into());
    }
    Ok((text, encoding))
}

fn utf16(bytes: &[u8], from: fn([u8; 2]) -> u16) -> Result<String, String> {
    let (pairs, rest) = bytes.as_chunks::<2>();
    if !rest.is_empty() {
        return Err("it is UTF-16 text that ends in the middle of a character".into());
    }
    let units: Vec<u16> = pairs.iter().map(|pair| from(*pair)).collect();
    String::from_utf16(&units).map_err(|_| "it is not valid UTF-16 text".into())
}

/// The bytes of a file with this text, which [`decode_text`] reads back.
pub fn encode_text(text: String, encoding: Encoding) -> Vec<u8> {
    let marked = |mark: &[u8], rest: &mut dyn Iterator<Item = u8>| {
        let mut bytes = mark.to_vec();
        bytes.extend(rest);
        bytes
    };
    let units = || text.encode_utf16();
    match encoding {
        Encoding::Utf8 => text.into_bytes(),
        Encoding::Utf8Marked => marked(UTF8_MARK, &mut text.bytes()),
        Encoding::Utf16LittleEndian => {
            marked(LITTLE_ENDIAN_MARK, &mut units().flat_map(u16::to_le_bytes))
        }
        Encoding::Utf16BigEndian => {
            marked(BIG_ENDIAN_MARK, &mut units().flat_map(u16::to_be_bytes))
        }
    }
}
