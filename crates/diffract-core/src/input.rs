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

/// The text of a file: UTF-8 or UTF-16 (with a byte order mark). Anything
/// else is refused rather than guessed, because a wrong guess would change
/// the data.
pub fn decode_text(bytes: Vec<u8>) -> Result<String, String> {
    let utf16 = |b: &[u8], from: fn([u8; 2]) -> u16| {
        let (pairs, _) = b.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().map(|pair| from(*pair)).collect();
        String::from_utf16(&units).map_err(|_| "it is not valid UTF-16 text".to_string())
    };
    match bytes.as_slice() {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, ..] => decode_text(bytes[3..].to_vec()),
        _ => String::from_utf8(bytes).map_err(|e| {
            let at = e.utf8_error().valid_up_to();
            let line = e.as_bytes()[..at].iter().filter(|b| **b == b'\n').count() + 1;
            format!("it is not UTF-8 text (first problem on line {}). Save it as UTF-8 and open it again", line)
        }),
    }
}
