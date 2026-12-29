//! What fills the window, one module per view.

mod diff;
pub mod edit;
mod empty;
mod large;
mod many;
mod table;

pub use diff::DiffViews;
pub use empty::show_if_empty;
pub use large::LargeView;
pub use many::ManyView;
pub use table::TableView;
