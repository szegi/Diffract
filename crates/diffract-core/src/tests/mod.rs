use crate::decode::DecodeKind;
use crate::json::{Member, Span, Value};
use crate::render::Owner;
use crate::table::{Arrangement, ArrayId};
use crate::*;

mod arrays;
mod comparing;
mod patches;
mod speed;
mod texts;
mod tolerance;
mod views;

use patches::assert_patch_roundtrip;

fn opts() -> Options {
    Options::default()
}

fn run(a: &str, b: &str, o: &Options) -> Comparison {
    let l = parse(a, true).unwrap();
    let r = parse(b, true).unwrap();
    compare_nodes(&l, &r, o)
}

fn kinds(c: &Comparison) -> Vec<(String, &'static str)> {
    c.changes
        .iter()
        .map(|ch| (ch.path().to_string(), ch.kind.code()))
        .collect()
}

fn session(a: &str, b: &str, o: &Options) -> Session {
    compare(a, b, o).session.expect("valid documents")
}

fn all_rows_paired(c: &Comparison) -> bool {
    c.rows
        .iter()
        .all(|row| row.line(Side::Left).is_some() && row.line(Side::Right).is_some())
}

fn sort_items(path: &str, field: Option<&str>) -> sort::SortRule {
    sort::SortRule {
        path: path.into(),
        target: sort::SortTarget::Items {
            field: field.map(String::from),
        },
        sort_as: sort::SortAs::Auto,
        descending: false,
    }
}

fn changed(a: &str, b: &str, o: &Options) -> Vec<(String, &'static str)> {
    let mut v = kinds(&run(a, b, o));
    v.sort();
    v
}
