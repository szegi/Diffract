//! Showing JSON text: syntax colours, emphasis and invisible characters.

mod chars;
mod invisible;
mod line;
mod selection;
mod shown;
mod tokens;

pub use chars::{count_chars, nth_char};
pub use invisible::describe as describe_invisible;
pub use line::{plain_job, LineLook, MAX_CHARS};
pub use selection::{word_at, SelectedPart, Selection, TextPos};
pub use shown::ShownLine;
