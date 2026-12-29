//! What the app knows, apart from how it is drawn.

mod changes;
mod comparison;
mod document;
pub mod labels;
mod options;

use std::sync::Arc;

use diffract_core::{Change, Session, Sides};
use serde::{Deserialize, Serialize};

use crate::settings::Settings;
pub use changes::{ChangeList, ListMode, ListRow};
pub use comparison::Comparison;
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
}

impl Model {
    /// The comparison, when both documents are valid.
    pub fn session(&self) -> Option<&Session> {
        self.comparison.as_ref()?.session()
    }

    pub fn selected_change(&self) -> Option<&Change> {
        self.session()?.cmp.changes.get(self.changes.selected()?)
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
