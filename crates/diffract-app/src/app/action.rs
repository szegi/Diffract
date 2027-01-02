//! Everything the interface can ask for. Views push actions while they are
//! drawn; the app carries them out afterwards, in one place.

use diffract_core::table::ArrayId;
use diffract_core::Side;

use crate::model::labels::SortSuggestion;
use crate::model::{ChangeId, View};

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    SetView(View),

    /// Select a difference and bring it into view.
    Select(ChangeId),
    /// Select a difference that is in view already.
    SelectHere(ChangeId),
    /// Select the difference this many places further in the list.
    Step(isize),
    SelectFirst,
    SelectLast,
    OpenInEditors(ChangeId),
    ShowInDiff(ChangeId),
    ToggleGroup(usize),
    /// The kind, text or layout of the list of differences changed.
    ListChanged,

    Document(Side, DocumentAction),
    FormatBoth,
    GoToError(Side),
    /// Open a file into the document that had the focus last.
    OpenHere,
    Swap,
    ClearBoth,
    LoadSample,
    Export(Export),

    ToggleOptions,
    /// The options changed. While somebody types, comparing waits a little.
    OptionsEdited {
        is_typing: bool,
    },
    RestoreDefaults,
    IgnorePath(String),
    SortArray(SortSuggestion),
    FilterEdited {
        is_typing: bool,
    },
    ClearFilter,
    ToggleTheme,

    ShowArray(ArrayId),
    Many(ManyAction),
    Large(LargeAction),
    Copy {
        text: String,
        message: String,
    },
    /// The answer to the question about unsaved changes.
    Close(CloseChoice),
    /// Show a message.
    Tell(String),
    /// Bring back what was replaced as a whole, on one side or the latest.
    Undo(Option<Side>),
    /// Take such an undo back.
    Redo(Option<Side>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentAction {
    Edited,
    Open,
    Paste,
    Copy,
    Save,
    Format,
    Minify,
    Sort,
    Clear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseChoice {
    Save,
    Discard,
    /// Keep the window open.
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Export {
    CopyPatch,
    SavePatch,
    SaveDiff,
    SaveReport,
    CopyPaths,
    CopyShown(Side),
    SaveShown(Side),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManyAction {
    PickFiles,
    AddModified,
    Remove(usize),
    /// Compare one target side by side, at a difference.
    OpenPair {
        target: usize,
        path: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LargeAction {
    PickFile(Side),
    Start,
    Cancel,
    SaveReport,
    /// Read the chosen files, starting at one of them.
    View(Side),
    /// Point out a listed record in both files.
    ViewSample(usize),
    CloseViewer,
    /// Open a listed record of both files side by side.
    OpenSample(usize),
}
