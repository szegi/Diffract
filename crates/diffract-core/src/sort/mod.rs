//! Sorting rules applied to both documents before they are compared.
//!
//! A rule names which arrays or objects it applies to (an ignore-path style
//! pattern), and how to order them: array items by a field or by their own
//! value, as text, number or date; or an object's properties by name.

mod dates;
mod key;
mod text;

use std::cmp::Ordering;

pub use dates::parse_date;
pub use text::{exact_number, natural_cmp, parse_number};

use crate::json::{Member, Node, Value};
use crate::path::{OwnedSeg, Pattern, Seg};
pub(crate) use key::lookup;
use key::{key_for, Key};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortAs {
    /// Numbers as numbers, dates as dates, everything else as text.
    Auto,
    Text,
    Number,
    Date,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SortTarget {
    /// Sort array items, by a (dotted) field of each item or by the item itself.
    Items { field: Option<String> },
    /// Sort an object's properties by name.
    Keys,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SortRule {
    /// Pattern source; empty or `$` means the root.
    pub path: String,
    pub target: SortTarget,
    pub sort_as: SortAs,
    pub descending: bool,
}

struct Compiled<'r> {
    rule: &'r SortRule,
    /// `None` matches only the root.
    pattern: Option<Pattern>,
}

impl<'r> Compiled<'r> {
    fn matches(&self, segs: &[Seg]) -> bool {
        match &self.pattern {
            None => segs.is_empty(),
            Some(p) => p.matches(segs),
        }
    }
}

/// Apply `rules` to `root` in place. Returns messages for rules whose path
/// could not be understood.
pub fn apply(root: &mut Node, rules: &[SortRule]) -> Vec<String> {
    let (compiled, errors) = compile(rules);
    if !compiled.is_empty() {
        walk(root, &compiled, &mut Vec::new());
    }
    errors
}

/// What [`apply`] would say about the rules.
pub fn rule_errors(rules: &[SortRule]) -> Vec<String> {
    compile(rules).1
}

fn compile(rules: &[SortRule]) -> (Vec<Compiled<'_>>, Vec<String>) {
    let mut errors = Vec::new();
    let mut compiled = Vec::new();
    for rule in rules {
        let pattern = match rule.path.trim() {
            "" | "$" => None,
            path => match Pattern::parse(path) {
                Ok(pattern) => Some(pattern),
                Err(e) => {
                    errors.push(format!("sort rule {path}: {e}"));
                    continue;
                }
            },
        };
        compiled.push(Compiled { rule, pattern });
    }
    (compiled, errors)
}

/// The first rule for `path` whose target `is_wanted`.
fn rule_for<'r>(
    rules: &[Compiled<'r>],
    path: &[OwnedSeg],
    is_wanted: fn(&SortTarget) -> bool,
) -> Option<&'r SortRule> {
    let path: Vec<Seg> = path.iter().map(OwnedSeg::as_seg).collect();
    let found = rules
        .iter()
        .find(|c| is_wanted(&c.rule.target) && c.matches(&path));
    found.map(|c| c.rule)
}

/// From the inside out, because the order of what is inside an item may
/// decide where the item goes.
fn walk(node: &mut Node, rules: &[Compiled], path: &mut Vec<OwnedSeg>) {
    match &mut node.value {
        Value::Array(items) => {
            for (i, item) in items.iter_mut().enumerate() {
                path.push(OwnedSeg::Index(i));
                walk(item, rules, path);
                path.pop();
            }
            if let Some(rule) = rule_for(rules, path, |t| matches!(t, SortTarget::Items { .. })) {
                sort_items(items, rule);
            }
        }
        Value::Object(members) => {
            for member in members.iter_mut() {
                path.push(OwnedSeg::Key(member.key.clone()));
                walk(&mut member.node, rules, path);
                path.pop();
            }
            if let Some(rule) = rule_for(rules, path, |t| *t == SortTarget::Keys) {
                sort_members(members, rule);
            }
        }
        _ => {}
    }
}

fn directed(order: Ordering, descending: bool) -> Ordering {
    if descending {
        order.reverse()
    } else {
        order
    }
}

fn sort_members(members: &mut [Member], rule: &SortRule) {
    let by_number = |a: &str, b: &str| match (parse_number(a), parse_number(b)) {
        (Some(x), Some(y)) => x.cmp(&y),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    };
    members.sort_by(|a, b| {
        let order = match rule.sort_as {
            SortAs::Number => by_number(&a.key, &b.key),
            _ => Ordering::Equal,
        };
        directed(
            order.then_with(|| natural_cmp(&a.key, &b.key)),
            rule.descending,
        )
    });
}

fn sort_items(items: &mut Vec<Node>, rule: &SortRule) {
    let SortTarget::Items { field } = &rule.target else {
        return;
    };
    let field = field.as_deref().map(str::trim).filter(|f| !f.is_empty());
    let mut keyed: Vec<(Key, Node)> = items
        .drain(..)
        .map(|item| {
            let value = match field {
                Some(field) => lookup(&item, field),
                None => Some(&item),
            };
            (key_for(value, rule.sort_as), item)
        })
        .collect();
    // Stable: equal keys keep their original order. Missing values go last
    // in either direction.
    keyed.sort_by(|(a, _), (b, _)| match (a, b) {
        (Key::Missing, Key::Missing) => Ordering::Equal,
        (Key::Missing, _) => Ordering::Greater,
        (_, Key::Missing) => Ordering::Less,
        _ => directed(a.order(b), rule.descending),
    });
    items.extend(keyed.into_iter().map(|(_, item)| item));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::{compact, parse, ParseOptions};

    fn sorted(src: &str, rules: &[SortRule]) -> String {
        let mut n = parse(src, ParseOptions::default()).unwrap();
        let errs = apply(&mut n, rules);
        assert!(errs.is_empty(), "{:?}", errs);
        compact(&n, usize::MAX)
    }

    fn items(path: &str, field: Option<&str>, as_: SortAs, desc: bool) -> SortRule {
        SortRule {
            path: path.into(),
            target: SortTarget::Items {
                field: field.map(String::from),
            },
            sort_as: as_,
            descending: desc,
        }
    }

    #[test]
    fn sorts_by_field_text_number_date() {
        let src = r#"{"users":[{"n":"bob","age":"30","at":"2026-03-01"},{"n":"Alice","age":4,"at":"01.12.2025"},{"n":"carl","age":100,"at":"2026-01-15T10:00:00+02:00"}]}"#;
        let names = |s: String| -> Vec<String> {
            s.split("\"n\":\"")
                .skip(1)
                .map(|x| x.split('"').next().unwrap().to_string())
                .collect()
        };
        assert_eq!(
            names(sorted(
                src,
                &[items("users", Some("n"), SortAs::Text, false)]
            )),
            ["Alice", "bob", "carl"]
        );
        assert_eq!(
            names(sorted(
                src,
                &[items("users", Some("age"), SortAs::Number, false)]
            )),
            ["Alice", "bob", "carl"]
        );
        assert_eq!(
            names(sorted(
                src,
                &[items("users", Some("age"), SortAs::Number, true)]
            )),
            ["carl", "bob", "Alice"]
        );
        assert_eq!(
            names(sorted(
                src,
                &[items("users", Some("at"), SortAs::Date, false)]
            )),
            ["Alice", "carl", "bob"]
        );
        assert_eq!(
            names(sorted(
                src,
                &[items("users", Some("at"), SortAs::Auto, true)]
            )),
            ["bob", "carl", "Alice"]
        );
    }

    #[test]
    fn scalars_nested_fields_missing_and_wildcards() {
        assert_eq!(
            sorted(
                r#"["b10","b9","A1"]"#,
                &[items("", None, SortAs::Text, false)]
            ),
            r#"["A1","b9","b10"]"#
        );
        assert_eq!(
            sorted("[3,1,2]", &[items("$", None, SortAs::Auto, true)]),
            "[3,2,1]"
        );
        // Missing values go last both ways.
        let src = r#"[{"x":2},{"y":1},{"x":1}]"#;
        assert_eq!(
            sorted(src, &[items("", Some("x"), SortAs::Number, false)]),
            r#"[{"x":1},{"x":2},{"y":1}]"#
        );
        assert_eq!(
            sorted(src, &[items("", Some("x"), SortAs::Number, true)]),
            r#"[{"x":2},{"x":1},{"y":1}]"#
        );
        // Dotted field.
        let src = r#"[{"c":{"z":2}},{"c":{"z":1}}]"#;
        assert_eq!(
            sorted(src, &[items("", Some("c.z"), SortAs::Auto, false)]),
            r#"[{"c":{"z":1}},{"c":{"z":2}}]"#
        );
        // ** reaches every array, including nested ones.
        let src = r#"{"a":[2,1],"b":{"c":[[9,8]]}}"#;
        assert_eq!(
            sorted(src, &[items("**", None, SortAs::Auto, false)]),
            r#"{"a":[1,2],"b":{"c":[[8,9]]}}"#
        );
        // [*] in the middle.
        let src = r#"{"o":[{"l":[3,1]},{"l":[2,0]}]}"#;
        assert_eq!(
            sorted(src, &[items("o[*].l", None, SortAs::Number, false)]),
            r#"{"o":[{"l":[1,3]},{"l":[0,2]}]}"#
        );
    }

    #[test]
    fn nested_lists_sort_from_the_inside_out() {
        let rules = [items("**", None, SortAs::Auto, false)];
        let sorted_first = sorted("[[2,1],[1,3]]", &rules);
        assert_eq!(sorted_first, "[[1,2],[1,3]]");
        assert_eq!(sorted("[[3,1],[1,2]]", &rules), sorted_first);
    }

    #[test]
    fn large_numbers_and_written_timestamps_sort_by_value() {
        let by = |sort_as| [items("", None, sort_as, false)];
        assert_eq!(
            sorted(
                "[9007199254740993,9007199254740992,1e400,-1e400]",
                &by(SortAs::Auto)
            ),
            "[-1e400,9007199254740992,9007199254740993,1e400]"
        );
        assert_eq!(
            sorted(
                r#"["1700000000","2001-01-01","1600000000000"]"#,
                &by(SortAs::Date)
            ),
            r#"["2001-01-01","1600000000000","1700000000"]"#
        );
    }

    #[test]
    fn sorts_object_keys() {
        let rule = |path: &str, desc| SortRule {
            path: path.into(),
            target: SortTarget::Keys,
            sort_as: SortAs::Text,
            descending: desc,
        };
        assert_eq!(
            sorted(
                r#"{"b":1,"a":{"z":1,"y":2},"c10":0,"c9":0}"#,
                &[rule("", false)]
            ),
            r#"{"a":{"z":1,"y":2},"b":1,"c9":0,"c10":0}"#
        );
        assert_eq!(
            sorted(r#"{"b":1,"a":{"z":1,"y":2}}"#, &[rule("a", true)]),
            r#"{"b":1,"a":{"z":1,"y":2}}"#
        );
        assert_eq!(
            sorted(r#"{"b":1,"a":{"y":1,"z":2}}"#, &[rule("**", true)]),
            r#"{"b":1,"a":{"z":2,"y":1}}"#
        );
    }

    #[test]
    fn number_like_words_do_not_break_sorting() {
        let keys: Vec<String> = (0..60)
            .map(|i| format!("\"{}{}\":1", ["nan", "", "inf", "-"][i % 4], i))
            .collect();
        let rule = SortRule {
            path: "".into(),
            target: SortTarget::Keys,
            sort_as: SortAs::Number,
            descending: false,
        };
        sorted(
            &format!(
                "{{{}, \"nan\":1, \"NaN\":2, \"infinity\":3}}",
                keys.join(",")
            ),
            &[rule],
        );
    }
}
