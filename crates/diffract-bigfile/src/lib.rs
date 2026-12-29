//! Showing and searching text files of any size without loading them.
//!
//! A file is shown as rows: its lines, with very long lines cut into pieces,
//! because a JSON document of any size can be a single line. A background
//! thread reads the file once and notes where every few thousandth row
//! begins. Any other row is found by reading on from there, so only what is
//! on screen is ever in memory.

mod file;
mod index;
mod rows;
mod search;
#[cfg(test)]
mod tests;

pub use file::{BigFile, Row};
pub use index::Extent;
pub use search::{Hit, Query, Search, MAX_HITS};
