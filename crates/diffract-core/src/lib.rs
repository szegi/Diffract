//! Diffract core: structural JSON comparison.
//!
//! [`compare`] compares two texts; the [`Session`] it returns answers what the
//! views ask. [`many`] compares one document with several others, and [`huge`]
//! compares record files that do not fit in memory. The crate has no
//! dependencies.

pub mod decode;
pub mod diff;
pub mod groups;
pub mod huge;
pub mod json;
pub mod many;
pub mod path;
pub mod render;
pub mod seqdiff;
pub mod sort;
pub mod table;
pub mod text;

mod compare;
mod input;
mod session;
mod side;
#[cfg(test)]
mod tests;
mod transform;
mod unitab;

pub use compare::{compare_nodes, Comparison};
pub use diff::{Change, ChangeKind, Display, KindCounts, Options};
pub use input::{decode_text, encode_text, with_big_stack, Encoding};
pub use json::{ParseError, ParseOptions};
pub use session::{compare, compare_unless, Document, InlineLine, Outcome, Session};
pub use side::{Side, Sides};
pub use transform::{has_comments, patch_to_string, transform, Transform};

use json::Node;

pub fn parse(text: &str, lenient: bool) -> Result<Node, ParseError> {
    json::parse(text, ParseOptions { lenient })
}
