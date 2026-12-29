//! Patterns that match paths, as used by the ignore list and sorting rules.

use super::Seg;

#[derive(Debug, Clone, PartialEq)]
enum PSeg {
    /// Exact property name.
    Key(String),
    /// Exact array index.
    Index(usize),
    /// Matches either a key or index whose text equals this (JSON Pointer input).
    Lit(String),
    /// `*` or `[*]`: any single segment.
    Any,
    /// `**`: any number of segments (including none).
    Deep,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pattern {
    segs: Vec<PSeg>,
    pub source: String,
}

impl Pattern {
    /// Parse a pattern such as `metadata.id`, `items[*].updatedAt`,
    /// `**.timestamp`, `$.a["b.c"]` or a JSON Pointer like `/items/0/id`.
    pub fn parse(source: &str) -> Result<Pattern, String> {
        let source = source.trim();
        if source.is_empty() {
            return Err("empty pattern".into());
        }
        let segs = match source.strip_prefix('/') {
            Some(pointer) => parse_pointer(pointer),
            None => Parser::new(source).all()?,
        };
        if segs.is_empty() {
            return Err("pattern matches the whole document".into());
        }
        Ok(Pattern {
            segs,
            source: source.to_string(),
        })
    }

    pub fn matches(&self, path: &[Seg]) -> bool {
        // Glob matching: on a mismatch only the latest `**` needs to grow, so
        // this is at worst pattern length × path length.
        let pat = &self.segs;
        let (mut p, mut i) = (0, 0);
        let mut star: Option<(usize, usize)> = None;
        while i < path.len() {
            if p < pat.len() && pat[p] == PSeg::Deep {
                star = Some((p + 1, i));
                p += 1;
            } else if p < pat.len() && seg_matches(&pat[p], &path[i]) {
                p += 1;
                i += 1;
            } else if let Some((sp, si)) = star {
                p = sp;
                i = si + 1;
                star = Some((sp, si + 1));
            } else {
                return false;
            }
        }
        pat[p..].iter().all(|s| *s == PSeg::Deep)
    }
}

fn parse_pointer(pointer: &str) -> Vec<PSeg> {
    let token = |token: &str| {
        let text = token.replace("~1", "/").replace("~0", "~");
        wildcard(&text).unwrap_or(PSeg::Lit(text))
    };
    pointer.split('/').map(token).collect()
}

fn wildcard(name: &str) -> Option<PSeg> {
    match name {
        "*" => Some(PSeg::Any),
        "**" => Some(PSeg::Deep),
        _ => None,
    }
}

/// Parses the accessor style, one segment after another.
struct Parser<'s> {
    source: &'s str,
    rest: &'s str,
}

impl<'s> Parser<'s> {
    fn new(source: &'s str) -> Parser<'s> {
        let rest = match source.strip_prefix('$') {
            Some(rest) if rest.is_empty() || rest.starts_with(['.', '[']) => rest,
            _ => source,
        };
        Parser { source, rest }
    }

    fn all(mut self) -> Result<Vec<PSeg>, String> {
        let mut segs = Vec::new();
        while !self.rest.is_empty() {
            if self.take('.') {
                continue;
            }
            segs.push(if !self.take('[') {
                self.name()
            } else if self.take('"') {
                self.quoted('"')?
            } else if self.take('\'') {
                self.quoted('\'')?
            } else {
                self.index()?
            });
        }
        Ok(segs)
    }

    fn take(&mut self, c: char) -> bool {
        let after = self.rest.strip_prefix(c);
        self.rest = after.unwrap_or(self.rest);
        after.is_some()
    }

    fn name(&mut self) -> PSeg {
        let end = self.rest.find(['.', '[']).unwrap_or(self.rest.len());
        let (name, rest) = self.rest.split_at(end);
        self.rest = rest;
        let name = name.trim();
        wildcard(name).unwrap_or_else(|| PSeg::Key(name.to_string()))
    }

    /// `[3]`, `[*]` or `[]`, after the bracket.
    fn index(&mut self) -> Result<PSeg, String> {
        let (inner, rest) = self
            .rest
            .split_once(']')
            .ok_or_else(|| format!("unclosed '[' in '{}'", self.source))?;
        self.rest = rest;
        match inner.trim() {
            "" | "*" => Ok(PSeg::Any),
            inner => inner
                .parse()
                .map(PSeg::Index)
                .map_err(|_| format!("'[{inner}]' is not an index or [*]")),
        }
    }

    /// `["name"]` or `['name']`, after the opening quote.
    fn quoted(&mut self, quote: char) -> Result<PSeg, String> {
        // Rewritten as the inside of a JSON string, which knows the escapes.
        let mut json = String::new();
        let mut chars = self.rest.chars();
        let mut closed = false;
        while let Some(c) = chars.next() {
            match c {
                _ if c == quote => {
                    closed = true;
                    break;
                }
                '"' => json.push_str("\\\""),
                '\\' => match chars.next() {
                    Some('\'') => json.push('\''),
                    escaped => {
                        json.push('\\');
                        json.extend(escaped);
                    }
                },
                _ => json.push(c),
            }
        }
        self.rest = chars.as_str();
        let name = crate::json::unescape(&json)
            .ok_or_else(|| format!("bad escape in '{}'", self.source))?;
        if !closed || !self.take(']') {
            return Err(format!("unclosed [\"...\"] in '{}'", self.source));
        }
        Ok(PSeg::Key(name))
    }
}

fn seg_matches(p: &PSeg, seg: &Seg) -> bool {
    match (p, seg) {
        (PSeg::Any, _) => true,
        (PSeg::Key(k), Seg::Key(s)) => k == s,
        (PSeg::Index(n), Seg::Index(i)) => n == i,
        (PSeg::Lit(l), Seg::Key(s)) => l == s,
        (PSeg::Lit(l), Seg::Index(i)) => l.parse::<usize>().map(|n| n == *i).unwrap_or(false),
        _ => false,
    }
}

/// A set of compiled ignore patterns.
#[derive(Debug, Clone, Default)]
pub struct IgnoreSet {
    pub patterns: Vec<Pattern>,
}

impl IgnoreSet {
    /// Compile one pattern per line; blank lines and `#` comments are skipped.
    /// Returns the set plus human-readable errors for lines that failed.
    pub fn compile<S: AsRef<str>>(lines: &[S]) -> (IgnoreSet, Vec<String>) {
        let mut patterns = Vec::new();
        let mut errors = Vec::new();
        for l in lines {
            let l = l.as_ref().trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            match Pattern::parse(l) {
                Ok(p) => patterns.push(p),
                Err(e) => errors.push(format!("{}: {}", l, e)),
            }
        }
        (IgnoreSet { patterns }, errors)
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.patterns.is_empty()
    }

    pub fn matches(&self, path: &[Seg]) -> bool {
        !self.patterns.is_empty() && self.patterns.iter().any(|p| p.matches(path))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{display, parse_display, OwnedSeg};
    use super::*;

    #[test]
    fn patterns_match() {
        let p = Pattern::parse("items[*].updatedAt").unwrap();
        assert!(p.matches(&[Seg::Key("items"), Seg::Index(4), Seg::Key("updatedAt")]));
        assert!(!p.matches(&[Seg::Key("items"), Seg::Index(4)]));

        let p = Pattern::parse("$.metadata.id").unwrap();
        assert!(p.matches(&[Seg::Key("metadata"), Seg::Key("id")]));

        let p = Pattern::parse("**.timestamp").unwrap();
        assert!(p.matches(&[Seg::Key("timestamp")]));
        assert!(p.matches(&[Seg::Key("a"), Seg::Index(1), Seg::Key("timestamp")]));
        assert!(!p.matches(&[Seg::Key("a"), Seg::Key("timestamps")]));

        let p = Pattern::parse(r#"a["b.c"]"#).unwrap();
        assert!(p.matches(&[Seg::Key("a"), Seg::Key("b.c")]));

        let p = Pattern::parse("/items/0/id").unwrap();
        assert!(p.matches(&[Seg::Key("items"), Seg::Index(0), Seg::Key("id")]));

        let p = Pattern::parse("tags[1]").unwrap();
        assert!(p.matches(&[Seg::Key("tags"), Seg::Index(1)]));
        assert!(!p.matches(&[Seg::Key("tags"), Seg::Index(2)]));
    }

    #[test]
    fn unusual_keys_round_trip() {
        for key in [
            "a\nb",
            "tab\there",
            "\u{1}",
            "q\"uote",
            "back\\slash",
            "$",
            "",
            "a.b",
            "x[0]",
            "it's",
            "*",
            "**",
            "#x",
            "/y",
        ] {
            let segs = [Seg::Key("root"), Seg::Key(key), Seg::Index(3)];
            let shown = display(&segs);
            let p = Pattern::parse(&shown).unwrap();
            assert!(p.matches(&segs), "{:?} via {}", key, shown);
            assert_eq!(parse_display(&shown)[1], OwnedSeg::Key(key.into()));
        }
        // A property called $ is not the document root.
        let shown = display(&[Seg::Key("$"), Seg::Key("z")]);
        let p = Pattern::parse(&shown).unwrap();
        assert!(p.matches(&[Seg::Key("$"), Seg::Key("z")]) && !p.matches(&[Seg::Key("z")]));
        assert!(Pattern::parse("a['it\\'s \"x\"']")
            .unwrap()
            .matches(&[Seg::Key("a"), Seg::Key("it's \"x\"")]));
    }

    #[test]
    fn many_double_stars_stay_fast() {
        let p = Pattern::parse("**.**.**.**.**.**.**.zz").unwrap();
        let path: Vec<Seg> = (0..2000).map(|_| Seg::Key("a")).collect();
        let t = std::time::Instant::now();
        for _ in 0..100 {
            assert!(!p.matches(&path));
        }
        assert!(t.elapsed().as_secs() < 2);
        let p = Pattern::parse("a.**.b.**.c").unwrap();
        let k = |s: &str| p.matches(&s.split('.').map(Seg::Key).collect::<Vec<_>>());
        assert!(k("a.b.c") && k("a.x.b.b.y.c") && !k("a.x.c") && !k("a.b.c.d"));
    }

    #[test]
    fn compile_reports_errors() {
        let (set, errs) = IgnoreSet::compile(&["a.b", "", "# comment", "x[abc]"]);
        assert_eq!(set.patterns.len(), 1);
        assert_eq!(errs.len(), 1);
    }
}
