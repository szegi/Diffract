use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Key,
    String,
    Number,
    Literal,
    Punctuation,
}

/// The JSON tokens of one line. Text that is no token is left out.
pub fn tokenize(line: &str) -> Vec<(Range<usize>, TokenKind)> {
    let bytes = line.as_bytes();
    let mut tokens = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        let kind = match bytes[at] {
            b'"' => {
                at = string_end(bytes, at);
                if is_key(bytes, at) {
                    TokenKind::Key
                } else {
                    TokenKind::String
                }
            }
            b'-' | b'0'..=b'9' => {
                at += run(&bytes[at..], |b| {
                    matches!(b, b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
                });
                TokenKind::Number
            }
            b'{' | b'}' | b'[' | b']' | b',' | b':' => {
                at += 1;
                TokenKind::Punctuation
            }
            b if b.is_ascii_alphabetic() => {
                at += run(&bytes[at..], |b| b.is_ascii_alphanumeric());
                if !matches!(&line[start..at], "true" | "false" | "null") {
                    continue;
                }
                TokenKind::Literal
            }
            _ => {
                at += 1;
                continue;
            }
        };
        tokens.push((start..at, kind));
    }
    tokens
}

fn run(bytes: &[u8], belongs: impl Fn(u8) -> bool) -> usize {
    bytes.iter().take_while(|b| belongs(**b)).count()
}

/// Past the closing quote, or the end of the line.
fn string_end(bytes: &[u8], open: usize) -> usize {
    let mut at = open + 1;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'"' => return at + 1,
            _ => at += 1,
        }
    }
    bytes.len()
}

fn is_key(bytes: &[u8], after: usize) -> bool {
    let rest = &bytes[after..];
    rest.get(run(rest, |b| b == b' ')) == Some(&b':')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_tokens_apart() {
        let line = r#"  "a\"é" : [-1.5e3, true, "x:", nul], "#;
        let found: Vec<(&str, TokenKind)> = tokenize(line)
            .into_iter()
            .map(|(range, kind)| (&line[range], kind))
            .collect();
        use TokenKind::*;
        assert_eq!(
            found,
            [
                (r#""a\"é""#, Key),
                (":", Punctuation),
                ("[", Punctuation),
                ("-1.5e3", Number),
                (",", Punctuation),
                ("true", Literal),
                (",", Punctuation),
                (r#""x:""#, String),
                (",", Punctuation),
                ("]", Punctuation),
                (",", Punctuation),
            ]
        );
        // A line that is cut inside a string, right after a backslash.
        assert_eq!(tokenize("\"ab\\")[0].0, 0..4);
    }
}
