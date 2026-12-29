//! Differences in words.

use diffract_core::groups::Group;
use diffract_core::path::{display, generalize, parse_display, OwnedSeg, Seg};
use diffract_core::{Change, ChangeKind};

use crate::format::count;

pub fn kind_label(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Added => "Added",
        ChangeKind::Removed => "Removed",
        ChangeKind::Modified => "Changed",
        ChangeKind::Reordered => "Reordered",
        ChangeKind::Moved => "Moved",
        ChangeKind::Renamed => "Renamed",
    }
}

/// What happened, a little more exact than the kind.
pub fn change_label(change: &Change) -> &'static str {
    match change.kind {
        _ if change.invisible.is_some() => "Invisible only",
        ChangeKind::Modified if change.type_changed => "Type changed",
        ChangeKind::Moved if change.value_changed => "Moved, changed",
        ChangeKind::Renamed if change.value_changed => "Renamed, changed",
        kind => kind_label(kind),
    }
}

pub fn path_label(path: &str) -> &str {
    if path.is_empty() {
        "(root)"
    } else {
        path
    }
}

/// "Changed in 412 of 1,000 items"
pub fn group_label(group: &Group, example: &Change, size: usize) -> String {
    let noun = group.noun();
    let total = match example.kind {
        ChangeKind::Added => group.items.right,
        _ => group.items.left,
    };
    let share = if total > 0 {
        format!("{} of {} {noun}", count(size), count(total))
    } else {
        format!("{} {noun}", count(size))
    };
    if example.invisible.is_some() {
        return format!("Invisible characters only, in {share}");
    }
    let or_empty = |text: &Option<String>| text.clone().unwrap_or_default();
    match example.kind {
        ChangeKind::Modified if example.type_changed => {
            format!("Became {} in {share}", example.right_type.unwrap_or("?"))
        }
        ChangeKind::Modified => format!("Changed in {share}"),
        ChangeKind::Added if group.is_whole_item() => format!("{} {noun} added", count(size)),
        ChangeKind::Added => format!("Added in {share}"),
        ChangeKind::Removed if group.is_whole_item() => format!("{share} removed"),
        ChangeKind::Removed => format!("Removed from {share}"),
        ChangeKind::Moved => format!("{share} moved"),
        ChangeKind::Renamed => format!("Renamed to {} in {share}", or_empty(&example.right_key)),
        ChangeKind::Reordered => format!("Property order differs in {share}"),
    }
}

/// How a part of a difference's summary is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Plain,
    Old,
    New,
    Key,
    /// Words between values.
    Link,
    /// How far a number or date moved.
    Delta,
}

/// The values of a difference on one line.
pub fn value_parts(change: &Change) -> Vec<(Part, String)> {
    if let Some(notes) = &change.invisible {
        return vec![(Part::Plain, notes.first().cloned().unwrap_or_default())];
    }
    let text = |text: &Option<String>| text.clone().unwrap_or_default();
    let place = |path: &Option<String>| path_label(path.as_deref().unwrap_or("")).to_string();
    let old = || (Part::Old, text(&change.left_value));
    let new = || (Part::New, text(&change.right_value));
    let to = || (Part::Link, " to ".to_string());
    let mut parts = match change.kind {
        ChangeKind::Added => return vec![new()],
        ChangeKind::Removed => return vec![old()],
        ChangeKind::Reordered => return vec![(Part::Plain, "Property order differs".into())],
        ChangeKind::Moved => {
            let from = (Part::Old, place(&change.left_path));
            return vec![from, to(), (Part::New, place(&change.right_path))];
        }
        ChangeKind::Modified => vec![old(), to(), new()],
        ChangeKind::Renamed => {
            let from = (Part::Key, text(&change.left_key));
            let mut parts = vec![from, to(), (Part::Key, text(&change.right_key))];
            let is_scalar = !text(&change.left_value).starts_with(['[', '{']);
            if change.value_changed && is_scalar {
                parts.extend([(Part::Link, ", ".into()), old(), to(), new()]);
            }
            parts
        }
    };
    if let Some(delta) = &change.delta {
        parts.push((Part::Delta, format!("  {delta}")));
    }
    parts
}

/// A sort rule that would line up the array a difference is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortSuggestion {
    pub path: String,
    pub field: String,
}

pub fn sort_suggestion(change: &Change) -> Option<SortSuggestion> {
    let segs = parse_display(change.path());
    let is_index = |seg: &OwnedSeg| matches!(seg, OwnedSeg::Index(_));
    let item = segs.iter().rposition(is_index)?;
    let array: Vec<Seg> = segs[..item].iter().map(OwnedSeg::as_seg).collect();
    let field = match segs.get(item + 1) {
        Some(OwnedSeg::Key(key)) => key.clone(),
        _ => String::new(),
    };
    Some(SortSuggestion {
        path: generalize(&display(&array)),
        field,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use diffract_core::{compare, Options};

    #[test]
    fn suggests_sorting_the_innermost_array() {
        let left = r#"{"orders":[{"lines":[{"unit price":1}]}],"n":1}"#;
        let right = r#"{"orders":[{"lines":[{"unit price":2}]}],"n":2}"#;
        let session = compare(left, right, &Options::default()).session.unwrap();
        let suggestions: Vec<_> = session.cmp.changes.iter().map(sort_suggestion).collect();
        let line = SortSuggestion {
            path: "orders[*].lines".into(),
            field: "unit price".into(),
        };
        assert_eq!(suggestions, [Some(line), None]);
    }

    #[test]
    fn values_read_as_a_sentence() {
        let session = compare(r#"{"a":1}"#, r#"{"a":3}"#, &Options::default());
        let session = session.session.unwrap();
        let parts = value_parts(&session.cmp.changes[0]);
        let text: String = parts.into_iter().map(|(_, text)| text).collect();
        assert!(text.starts_with("1 to 3  +2"), "{text}");
    }
}
