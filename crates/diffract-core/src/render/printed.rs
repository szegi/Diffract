//! A printed document. Documents have millions of lines, so all lines share
//! one text and what is known about each is kept small.

use super::Owner;
use crate::decode::DecodeKind;

/// One line of a printed document.
#[derive(Debug, Clone, Copy)]
pub struct Line<'p> {
    pub text: &'p str,
    pub owner: Owner,
    /// Set on the first line of content that was decoded from a string.
    pub decoded: Option<DecodeKind>,
}

#[derive(Default)]
pub struct Printed {
    /// Every line, each followed by a line break.
    text: String,
    lines: Vec<StoredLine>,
    /// Per line; empty once the documents are lined up.
    aligning: Vec<Aligning>,
    /// First printed line of each change (indexed like the change list).
    pub(crate) change_line: Vec<Option<usize>>,
}

struct StoredLine {
    /// Where the line ends in the text, without its line break.
    end: usize,
    owner: Owner,
    decoded: Option<DecodeKind>,
}

/// What is needed only to line two documents up.
pub(super) struct Aligning {
    /// Lines with equal keys can stand in the same row.
    pub key: u64,
    /// The rename that the object or array around the line belongs to.
    pub renamed_parent: Owner,
    /// Part of a moved item: never shares a row with the other document.
    pub is_moved: bool,
}

impl Printed {
    pub(super) fn new(changes: usize) -> Printed {
        Printed {
            change_line: vec![None; changes],
            ..Printed::default()
        }
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn line(&self, index: usize) -> Option<Line<'_>> {
        let line = self.lines.get(index)?;
        let start = match index {
            0 => 0,
            _ => self.lines[index - 1].end + 1,
        };
        Some(Line {
            text: &self.text[start..line.end],
            owner: line.owner,
            decoded: line.decoded,
        })
    }

    pub fn lines(&self) -> impl Iterator<Item = Line<'_>> {
        (0..self.line_count()).filter_map(|index| self.line(index))
    }

    pub fn into_text(mut self) -> String {
        self.text.pop();
        self.text
    }

    /// Where to write the next line, before [`Printed::end_line`].
    pub(super) fn text_mut(&mut self) -> &mut String {
        &mut self.text
    }

    pub(super) fn end_line(&mut self, owner: Owner, aligning: Aligning) {
        self.lines.push(StoredLine {
            end: self.text.len(),
            owner,
            decoded: None,
        });
        self.text.push('\n');
        self.aligning.push(aligning);
    }

    pub(super) fn set_decoded(&mut self, line: usize, kind: Option<DecodeKind>) {
        self.lines[line].decoded = kind;
    }

    pub(super) fn owner(&self, line: usize) -> Owner {
        self.lines[line].owner
    }

    pub(super) fn is_moved(&self, line: usize) -> bool {
        self.aligning[line].is_moved
    }

    pub(super) fn can_share_row(&self, line: usize, other: &Printed, other_line: usize) -> bool {
        self.aligning[line].key == other.aligning[other_line].key
    }

    pub(super) fn align_keys(&self) -> Vec<u64> {
        self.aligning.iter().map(|line| line.key).collect()
    }

    /// A line without a counterpart belongs to the rename it is inside of.
    pub(crate) fn claim_for_renamed_parent(&mut self, line: usize) {
        let owner = &mut self.lines[line].owner;
        if *owner == Owner::Nobody {
            *owner = self.aligning[line].renamed_parent;
        }
    }

    /// Untouched lines are the same in both documents even when their text
    /// differs (a comma, or values equal under the options).
    pub(crate) fn is_same_line(&self, line: usize, other: &Printed, other_line: usize) -> bool {
        self.owner(line).change().is_none()
            && other.owner(other_line).change().is_none()
            && self.can_share_row(line, other, other_line)
    }

    /// Give back the memory that was needed to line the documents up.
    pub(crate) fn finish_aligning(&mut self) {
        self.aligning = Vec::new();
        self.lines.shrink_to_fit();
        self.text.shrink_to_fit();
    }
}
