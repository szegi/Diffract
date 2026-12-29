//! The list of differences: filtered, grouped, and with one selected.

use std::collections::{HashMap, HashSet};

use diffract_core::groups::GroupId;
use diffract_core::{Change, ChangeKind, Session};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListMode {
    /// Differences that repeat across array items share a row.
    #[default]
    Grouped,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListRow {
    /// An index into [`ChangeList::groups`].
    Group(usize),
    Change {
        change: usize,
        is_in_group: bool,
    },
}

pub struct ChangeGroup {
    pub id: GroupId,
    /// At least two differences.
    pub members: Vec<usize>,
    pub is_open: bool,
}

/// What stays the same about a group when the documents are compared again.
#[derive(PartialEq, Eq, Hash)]
struct GroupName {
    kind: ChangeKind,
    path: String,
    became: Option<&'static str>,
    renamed_to: Option<String>,
    is_invisible: bool,
}

#[derive(Default)]
pub struct ChangeList {
    /// Show only this kind.
    pub kind: Option<ChangeKind>,
    /// Show only differences whose path or value contains this.
    pub query: String,
    rows: Vec<ListRow>,
    groups: Vec<ChangeGroup>,
    /// The listed differences in the order of the list, closed groups
    /// included.
    visible: Vec<usize>,
    position: HashMap<usize, usize>,
    group_of: HashMap<usize, usize>,
    open_groups: HashSet<GroupName>,
    selected: Option<usize>,
}

impl ChangeList {
    pub fn rows(&self) -> &[ListRow] {
        &self.rows
    }

    pub fn group(&self, index: usize) -> &ChangeGroup {
        &self.groups[index]
    }

    pub fn visible(&self) -> &[usize] {
        &self.visible
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn select(&mut self, change: Option<usize>) {
        self.selected = change;
    }

    /// Where the selected difference is among the visible ones.
    pub fn selected_position(&self) -> Option<usize> {
        self.position.get(&self.selected?).copied()
    }

    /// The difference `steps` further, going around at the ends.
    pub fn neighbour(&self, steps: isize) -> Option<usize> {
        let count = self.visible.len() as isize;
        let next = match self.selected_position() {
            _ if count == 0 => return None,
            Some(at) => (at as isize + steps).rem_euclid(count),
            None if steps > 0 => 0,
            None => count - 1,
        };
        Some(self.visible[next as usize])
    }

    pub fn toggle_group(&mut self, index: usize, session: &Session, mode: ListMode) {
        let name = name(
            session,
            self.groups[index].id,
            self.groups[index].members[0],
        );
        if !self.open_groups.remove(&name) {
            self.open_groups.insert(name);
        }
        self.rebuild(session, mode);
    }

    /// Open the group that holds a difference. Returns the row it is in.
    pub fn row_of(&mut self, change: usize, session: &Session, mode: ListMode) -> Option<usize> {
        if let Some(&group) = self.group_of.get(&change) {
            if !self.groups[group].is_open {
                self.toggle_group(group, session, mode);
            }
        }
        let is_it =
            |row: &ListRow| matches!(row, ListRow::Change { change: c, .. } if *c == change);
        self.rows.iter().position(is_it)
    }

    /// Fill the list from a comparison.
    pub fn rebuild(&mut self, session: &Session, mode: ListMode) {
        let listed = self.matching(session);
        self.rows.clear();
        self.groups.clear();
        self.group_of.clear();
        self.visible.clear();
        if mode == ListMode::Grouped {
            self.add_groups(session, &listed);
        }
        for change in listed {
            if !self.group_of.contains_key(&change) {
                self.visible.push(change);
                self.rows.push(ListRow::Change {
                    change,
                    is_in_group: false,
                });
            }
        }
        let positions = self.visible.iter().enumerate();
        self.position = positions.map(|(at, change)| (*change, at)).collect();
    }

    pub fn clear(&mut self) {
        *self = ChangeList {
            kind: self.kind,
            query: std::mem::take(&mut self.query),
            open_groups: std::mem::take(&mut self.open_groups),
            ..ChangeList::default()
        };
    }

    fn matching(&self, session: &Session) -> Vec<usize> {
        let query = self.query.trim().to_lowercase();
        let changes = session.cmp.changes.iter().zip(&session.cmp.hidden);
        let is_listed = |change: &Change| {
            self.kind.is_none_or(|kind| kind == change.kind)
                && (query.is_empty() || contains(change, &query))
        };
        changes
            .enumerate()
            .filter(|(_, (change, hidden))| !**hidden && is_listed(change))
            .map(|(index, _)| index)
            .collect()
    }

    /// Rows for groups of two or more, the largest group first.
    fn add_groups(&mut self, session: &Session, listed: &[usize]) {
        let mut members: HashMap<GroupId, Vec<usize>> = HashMap::new();
        for &change in listed {
            if let Some(id) = session.groups.of(change) {
                members.entry(id).or_default().push(change);
            }
        }
        let mut groups: Vec<_> = members.into_iter().filter(|(_, m)| m.len() > 1).collect();
        groups.sort_by_key(|(_, members)| (std::cmp::Reverse(members.len()), members[0]));
        for (index, (id, members)) in groups.into_iter().enumerate() {
            let is_open = self.open_groups.contains(&name(session, id, members[0]));
            self.rows.push(ListRow::Group(index));
            for &change in &members {
                self.group_of.insert(change, index);
                if is_open {
                    self.rows.push(ListRow::Change {
                        change,
                        is_in_group: true,
                    });
                }
            }
            self.visible.extend_from_slice(&members);
            self.groups.push(ChangeGroup {
                id,
                members,
                is_open,
            });
        }
    }
}

fn name(session: &Session, id: GroupId, member: usize) -> GroupName {
    let change = &session.cmp.changes[member];
    let is_renamed = change.kind == ChangeKind::Renamed;
    GroupName {
        kind: change.kind,
        path: session.groups.get(id).path.clone(),
        became: change.right_type.filter(|_| change.type_changed),
        renamed_to: change.right_key.clone().filter(|_| is_renamed),
        is_invisible: change.invisible.is_some(),
    }
}

fn contains(change: &Change, query: &str) -> bool {
    let texts = [
        &change.left_path,
        &change.right_path,
        &change.left_value,
        &change.right_value,
    ];
    let mut texts = texts.into_iter().flatten();
    texts.any(|text| text.to_lowercase().contains(query))
}

#[cfg(test)]
mod tests {
    use super::*;
    use diffract_core::{compare, Options};

    fn session() -> Session {
        let left = r#"{"items":[{"id":1,"p":1},{"id":2,"p":2},{"id":3,"p":3}],"name":"x"}"#;
        let right = r#"{"items":[{"id":1,"p":5},{"id":2,"p":6},{"id":3,"p":7}],"name":"y"}"#;
        let outcome = compare(left, right, &Options::default());
        outcome.session.unwrap()
    }

    #[test]
    fn repeated_differences_share_a_row() {
        let session = session();
        let mut list = ChangeList::default();
        list.rebuild(&session, ListMode::Grouped);
        assert_eq!(list.rows().len(), 2);
        assert_eq!(list.visible().len(), 4);

        // Showing a member opens its group, which stays open.
        let member = list.group(0).members[1];
        assert_eq!(list.row_of(member, &session, ListMode::Grouped), Some(2));
        assert_eq!(list.rows().len(), 5);
        list.rebuild(&session, ListMode::Grouped);
        assert_eq!(list.rows().len(), 5);

        list.rebuild(&session, ListMode::All);
        assert_eq!(list.rows().len(), 4);
    }

    #[test]
    fn stepping_goes_around() {
        let session = session();
        let mut list = ChangeList::default();
        assert_eq!(list.neighbour(1), None);
        list.rebuild(&session, ListMode::Grouped);
        let (first, last) = (list.visible()[0], list.visible()[3]);
        assert_eq!(list.neighbour(1), Some(first));
        assert_eq!(list.neighbour(-1), Some(last));
        list.select(Some(last));
        assert_eq!(list.neighbour(1), Some(first));
        list.query = "NAME".into();
        list.rebuild(&session, ListMode::Grouped);
        assert_eq!(list.visible().len(), 1);
        list.kind = Some(ChangeKind::Added);
        list.rebuild(&session, ListMode::Grouped);
        assert!(list.rows().is_empty());
    }
}
