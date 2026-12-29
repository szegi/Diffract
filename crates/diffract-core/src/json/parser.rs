use super::{Member, Node, Number, Span, Value};

/// JSON allows escapes for lone surrogates (`"\ud800"`), which a Rust string
/// cannot hold. They are kept as the last 2,048 private-use code points and
/// written back as escapes, so nothing is lost or merged.
pub(super) const SURROGATE_BASE: u32 = 0x10_F800;

fn lone_surrogate(cp: u32) -> Option<char> {
    if (0xD800..0xE000).contains(&cp) {
        char::from_u32(SURROGATE_BASE + (cp - 0xD800))
    } else {
        None
    }
}

/// Undo the escapes of a quoted JSON string body (used for paths).
pub fn unescape(body: &str) -> Option<String> {
    let quoted = format!("\"{}\"", body);
    match parse(&quoted, ParseOptions::default()).ok()?.value {
        Value::String(s) => Some(s),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub message: String,
    /// 1-based line.
    pub line: u32,
    /// 1-based column (in characters).
    pub column: u32,
    /// Byte offset of the error position.
    pub offset: u32,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Line {}, column {}: {}",
            self.line, self.column, self.message
        )
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ParseOptions {
    /// Accept `//` and `/* */` comments and trailing commas.
    pub lenient: bool,
}

/// Deepest nesting accepted, to keep recursion bounded.
pub const MAX_DEPTH: usize = 4000;

pub fn parse(text: &str, opts: ParseOptions) -> Result<Node, ParseError> {
    let mut p = Parser {
        src: text.as_bytes(),
        pos: 0,
        line: 1,
        col: 1,
        lenient: opts.lenient,
    };
    // Skip a UTF-8 byte order mark.
    if p.src.starts_with(&[0xEF, 0xBB, 0xBF]) {
        p.bump();
        p.bump();
        p.bump();
    }
    p.skip_ws()?;
    if p.at_end() {
        return Err(p.err("Document is empty"));
    }
    let node = p.value(0)?;
    p.skip_ws()?;
    if !p.at_end() {
        return Err(p.err(&format!(
            "Unexpected {} after the end of the JSON value",
            p.describe_current()
        )));
    }
    Ok(node)
}

struct Parser<'a> {
    src: &'a [u8],
    pos: usize,
    line: u32,
    col: u32,
    lenient: bool,
}

impl<'a> Parser<'a> {
    #[inline]
    fn at_end(&self) -> bool {
        self.pos >= self.src.len()
    }

    #[inline]
    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    #[inline]
    fn bump(&mut self) {
        let b = self.src[self.pos];
        self.pos += 1;
        if b & 0xC0 != 0x80 {
            // Lead byte (or ASCII): one character starts here.
            if b == b'\n' {
                self.line += 1;
                self.col = 1;
            } else {
                self.col += 1;
            }
        }
    }

    fn err(&self, msg: &str) -> ParseError {
        ParseError {
            message: msg.to_string(),
            line: self.line,
            column: self.col,
            offset: self.pos as u32,
        }
    }

    fn describe_current(&self) -> String {
        match self.peek() {
            None => "end of input".into(),
            Some(_) => {
                let rest = std::str::from_utf8(
                    &self.src[self.pos..std::cmp::min(self.pos + 4, self.src.len())],
                )
                .ok()
                .and_then(|s| s.chars().next())
                .or_else(|| {
                    // Slice may cut a multi-byte char; decode lossily.
                    String::from_utf8_lossy(&self.src[self.pos..])
                        .chars()
                        .next()
                });
                match rest {
                    Some(c) if c.is_control() => format!("control character U+{:04X}", c as u32),
                    Some(c) => format!("character '{}'", c),
                    None => "character".into(),
                }
            }
        }
    }

    fn skip_ws(&mut self) -> Result<(), ParseError> {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\n' | b'\r') => self.bump(),
                Some(b'/') if self.lenient => match self.src.get(self.pos + 1) {
                    Some(b'/') => {
                        while let Some(b) = self.peek() {
                            if b == b'\n' {
                                break;
                            }
                            self.bump();
                        }
                    }
                    Some(b'*') => {
                        let start = self.err("Unterminated block comment");
                        self.bump();
                        self.bump();
                        loop {
                            match self.peek() {
                                None => return Err(start),
                                Some(b'*') if self.src.get(self.pos + 1) == Some(&b'/') => {
                                    self.bump();
                                    self.bump();
                                    break;
                                }
                                _ => self.bump(),
                            }
                        }
                    }
                    _ => return Ok(()),
                },
                _ => return Ok(()),
            }
        }
    }

    fn mark(&self) -> (u32, u32) {
        (self.pos as u32, self.line)
    }

    fn span_from(&self, m: (u32, u32)) -> Span {
        Span {
            start: m.0,
            end: self.pos as u32,
            line: m.1,
        }
    }

    fn value(&mut self, depth: usize) -> Result<Node, ParseError> {
        if depth > MAX_DEPTH {
            return Err(self.err("Nesting is too deep"));
        }
        let m = self.mark();
        let value = match self.peek() {
            None => return Err(self.err("Unexpected end of input, expected a value")),
            Some(b'{') => self.object(depth)?,
            Some(b'[') => self.array(depth)?,
            Some(b'"') => Value::String(self.string()?),
            Some(b'-' | b'0'..=b'9') => Value::Number(self.number()?),
            Some(b't') => self.literal("true", Value::Bool(true))?,
            Some(b'f') => self.literal("false", Value::Bool(false))?,
            Some(b'n') => self.literal("null", Value::Null)?,
            Some(b'\'') => return Err(self.err("Strings must use double quotes")),
            Some(_) => {
                return Err(self.err(&format!(
                    "Unexpected {}, expected a value",
                    self.describe_current()
                )))
            }
        };
        Ok(Node {
            value,
            span: self.span_from(m),
            decoded: None,
        })
    }

    fn literal(&mut self, word: &str, v: Value) -> Result<Value, ParseError> {
        let w = word.as_bytes();
        if self.src.len() >= self.pos + w.len() && &self.src[self.pos..self.pos + w.len()] == w {
            for _ in 0..w.len() {
                self.bump();
            }
            Ok(v)
        } else {
            Err(self.err(&format!(
                "Unexpected {}, expected a value",
                self.describe_current()
            )))
        }
    }

    fn number(&mut self) -> Result<Number, ParseError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.bump();
        }
        match self.peek() {
            Some(b'0') => {
                self.bump();
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(self.err("Numbers cannot have leading zeros"));
                }
            }
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.bump();
                }
            }
            _ => return Err(self.err("Invalid number, expected a digit")),
        }
        if self.peek() == Some(b'.') {
            self.bump();
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.err("Invalid number, expected a digit after '.'"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.bump();
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.bump();
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.bump();
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.err("Invalid number, expected a digit in the exponent"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.bump();
            }
        }
        // Safe: the slice is pure ASCII.
        let raw = std::str::from_utf8(&self.src[start..self.pos])
            .unwrap()
            .to_string();
        let value = raw.parse::<f64>().unwrap_or(f64::NAN);
        Ok(Number { raw, value })
    }

    fn hex4(&mut self) -> Result<u32, ParseError> {
        let mut v = 0u32;
        for _ in 0..4 {
            let d = match self.peek() {
                Some(c @ b'0'..=b'9') => (c - b'0') as u32,
                Some(c @ b'a'..=b'f') => (c - b'a' + 10) as u32,
                Some(c @ b'A'..=b'F') => (c - b'A' + 10) as u32,
                _ => return Err(self.err("Invalid \\u escape, expected 4 hex digits")),
            };
            v = v * 16 + d;
            self.bump();
        }
        Ok(v)
    }

    fn string(&mut self) -> Result<String, ParseError> {
        let open = self.err("Unterminated string");
        self.bump(); // opening quote
        let mut out: Vec<u8> = Vec::new();
        loop {
            // Fast path: copy a run of plain bytes.
            let run_start = self.pos;
            while let Some(b) = self.peek() {
                if b == b'"' || b == b'\\' || b < 0x20 {
                    break;
                }
                self.bump();
            }
            out.extend_from_slice(&self.src[run_start..self.pos]);
            match self.peek() {
                None => return Err(open),
                Some(b'"') => {
                    self.bump();
                    break;
                }
                Some(b'\\') => {
                    self.bump();
                    let c = match self.peek() {
                        None => return Err(open),
                        Some(c) => c,
                    };
                    match c {
                        b'"' => out.push(b'"'),
                        b'\\' => out.push(b'\\'),
                        b'/' => out.push(b'/'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'u' => {
                            self.bump();
                            let mut cp = self.hex4()?;
                            if (0xD800..0xDC00).contains(&cp)
                                && self.peek() == Some(b'\\')
                                && self.src.get(self.pos + 1) == Some(&b'u')
                            {
                                let save = (self.pos, self.line, self.col);
                                self.bump();
                                self.bump();
                                let lo = self.hex4()?;
                                if (0xDC00..0xE000).contains(&lo) {
                                    cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                                } else {
                                    (self.pos, self.line, self.col) = save;
                                }
                            }
                            let ch = lone_surrogate(cp)
                                .or_else(|| char::from_u32(cp))
                                .unwrap_or('\u{FFFD}');
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                            continue;
                        }
                        _ => {
                            return Err(
                                self.err(&format!("Invalid escape sequence '\\{}'", c as char))
                            )
                        }
                    }
                    self.bump();
                }
                Some(_) => {
                    return Err(
                        self.err("Unescaped control character in string (use \\n, \\t, ...)")
                    )
                }
            }
        }
        // Input is a &str and escapes produce valid UTF-8, so this cannot fail.
        Ok(String::from_utf8(out)
            .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
    }

    fn array(&mut self, depth: usize) -> Result<Value, ParseError> {
        self.bump(); // [
        let mut items = Vec::new();
        self.skip_ws()?;
        if self.peek() == Some(b']') {
            self.bump();
            return Ok(Value::Array(items));
        }
        loop {
            self.skip_ws()?;
            items.push(self.value(depth + 1)?);
            self.skip_ws()?;
            match self.peek() {
                Some(b',') => {
                    self.bump();
                    self.skip_ws()?;
                    if self.peek() == Some(b']') {
                        if self.lenient {
                            self.bump();
                            break;
                        }
                        return Err(self.err("Trailing comma before ']'"));
                    }
                }
                Some(b']') => {
                    self.bump();
                    break;
                }
                None => return Err(self.err("Unexpected end of input, expected ',' or ']'")),
                _ => {
                    return Err(self.err(&format!(
                        "Unexpected {}, expected ',' or ']'",
                        self.describe_current()
                    )))
                }
            }
        }
        Ok(Value::Array(items))
    }

    fn object(&mut self, depth: usize) -> Result<Value, ParseError> {
        self.bump(); // {
        let mut members = Vec::new();
        self.skip_ws()?;
        if self.peek() == Some(b'}') {
            self.bump();
            return Ok(Value::Object(members));
        }
        loop {
            self.skip_ws()?;
            match self.peek() {
                Some(b'"') => {}
                None => return Err(self.err("Unexpected end of input, expected a property name")),
                Some(b'\'') => return Err(self.err("Property names must use double quotes")),
                _ => {
                    return Err(self.err(&format!(
                        "Unexpected {}, expected a property name in double quotes",
                        self.describe_current()
                    )))
                }
            }
            let km = self.mark();
            let key = self.string()?;
            let key_span = self.span_from(km);
            self.skip_ws()?;
            if self.peek() != Some(b':') {
                return Err(self.err(&format!(
                    "Unexpected {}, expected ':' after property name",
                    self.describe_current()
                )));
            }
            self.bump();
            self.skip_ws()?;
            let node = self.value(depth + 1)?;
            members.push(Member {
                key,
                key_span,
                node,
            });
            self.skip_ws()?;
            match self.peek() {
                Some(b',') => {
                    self.bump();
                    self.skip_ws()?;
                    if self.peek() == Some(b'}') {
                        if self.lenient {
                            self.bump();
                            break;
                        }
                        return Err(self.err("Trailing comma before '}'"));
                    }
                }
                Some(b'}') => {
                    self.bump();
                    break;
                }
                None => return Err(self.err("Unexpected end of input, expected ',' or '}'")),
                _ => {
                    return Err(self.err(&format!(
                        "Unexpected {}, expected ',' or '}}'",
                        self.describe_current()
                    )))
                }
            }
        }
        Ok(Value::Object(members))
    }
}
