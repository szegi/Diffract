//! Showing JSON text: syntax colours, emphasis and invisible characters.

mod bidi;
mod chars;
mod invisible;
mod line;
mod selection;
mod shown;
mod tokens;

pub use bidi::{append as append_text, has_rtl, index_in_galley, x_in_galley, Places};
pub use chars::{count_chars, nth_char};
pub use invisible::describe as describe_invisible;
pub use line::{plain_line, LineLook, MAX_CHARS};
pub use selection::{word_at, SelectedPart, Selection, TextPos};
pub use shown::ShownLine;
