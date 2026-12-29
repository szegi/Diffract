use std::collections::HashMap;

use crate::json::Member;

/// Property lookup. Large objects get a hash index; the last occurrence of a
/// repeated key wins, like `JSON.parse`.
pub(super) struct Members<'m> {
    pub(super) list: &'m [Member],
    map: Option<HashMap<&'m str, usize>>,
}

impl<'m> Members<'m> {
    pub(super) fn new(list: &'m [Member]) -> Members<'m> {
        let map = (list.len() > 16).then(|| {
            list.iter()
                .enumerate()
                .map(|(i, m)| (m.key.as_str(), i))
                .collect()
        });
        Members { list, map }
    }
    #[inline]
    pub(super) fn find(&self, key: &str) -> Option<usize> {
        match &self.map {
            Some(m) => m.get(key).copied(),
            None => self.list.iter().rposition(|m| m.key == key),
        }
    }
    #[inline]
    pub(super) fn is_last(&self, i: usize) -> bool {
        self.find(&self.list[i].key) == Some(i)
    }

    /// The members that count, with their index: for a repeated name only
    /// the last one.
    pub(super) fn iter(&self) -> impl Iterator<Item = (usize, &'m Member)> + '_ {
        self.list
            .iter()
            .enumerate()
            .filter(|(i, _)| self.is_last(*i))
    }
}
