//! What the app knows, apart from how it is drawn.

mod changes;
mod comparison;
mod document;
pub mod labels;
mod options;

use std::sync::Arc;

use diffract_core::{Change, Session, Side, Sides};
use serde::{Deserialize, Serialize};

use crate::settings::Settings;
pub use changes::{ChangeList, ListMode, ListRow};
pub use comparison::{ChangeId, Comparison, Inputs, MOST_MARKS};
pub use document::{Content, Document, Source, PASTED};
pub use options::{
    FieldFilter, FilterMode, Indent, OptionSettings, RuleSortAs, RuleTarget, SortRuleSettings,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum View {
    #[default]
    Edit,
    Split,
    Inline,
    Table,
    Many,
    Large,
}

impl View {
    pub const ALL: [View; 6] = [
        View::Edit,
        View::Split,
        View::Inline,
        View::Table,
        View::Many,
        View::Large,
    ];
}

/// Shared by all views.
#[derive(Default)]
pub struct Model {
    pub settings: Settings,
    pub documents: Sides<Document>,
    /// What is typed into the field filter.
    pub filter_query: String,
    pub comparison: Option<Arc<Comparison>>,
    pub changes: ChangeList,
    /// Files are being read.
    pub is_opening: bool,
}

impl Model {
    /// The comparison, when both documents are valid.
    pub fn session(&self) -> Option<&Session> {
        self.comparison.as_ref()?.session()
    }

    pub fn selected_change(&self) -> Option<&Change> {
        self.session()?.cmp.changes.get(self.changes.selected()?)
    }

    /// What is going on, when the comparison is from before the documents came.
    pub fn progress(&self) -> Option<&'static str> {
        let comparison = self.comparison.as_ref()?;
        let is_new = |side: Side| comparison.is_empty(side) && !self.documents[side].is_blank();
        match () {
            () if self.is_opening => Some("Opening…"),
            () if Side::BOTH.into_iter().any(is_new) => Some("Comparing…"),
            () => None,
        }
    }

    /// What a comparison that starts now works with.
    pub fn inputs(&self) -> Inputs {
        Inputs {
            texts: Sides::from_fn(|side| self.documents[side].editor.state()),
            options: self.settings.options.to_core(&self.field_filter()),
        }
    }

    /// Where a difference is in the current comparison, if it is from that.
    pub fn index_of(&self, change: ChangeId) -> Option<usize> {
        self.comparison.as_ref()?.index_of(change)
    }

    /// The name of a difference of the current comparison.
    pub fn change_id(&self, index: usize) -> Option<ChangeId> {
        Some(self.comparison.as_ref()?.change_id(index))
    }

    pub fn field_filter(&self) -> FieldFilter {
        FieldFilter {
            query: self.filter_query.clone(),
            mode: self.settings.filter_mode,
        }
    }

    /// Fill the list of differences again after what it shows changed.
    pub fn refresh_changes(&mut self) {
        let session = self.comparison.as_ref().and_then(|c| c.session());
        match session {
            Some(session) => self.changes.rebuild(session, self.settings.list_mode),
            None => self.changes.clear(),
        }
    }
}
