use std::collections::HashMap;

use crate::json::Member;

/// Property lookup. Large objects get a hash index; the last occurrence of a
/// repeated key wins, like `JSON.parse`.
pub(crate) struct Members<'m> {
    pub(crate) list: &'m [Member],
    map: Option<HashMap<&'m str, usize>>,
}

impl<'m> Members<'m> {
    pub(crate) fn new(list: &'m [Member]) -> Members<'m> {
        let map = (list.len() > 16).then(|| {
            list.iter()
                .enumerate()
                .map(|(i, m)| (m.key.as_str(), i))
                .collect()
        });
        Members { list, map }
    }
    #[inline]
    pub(crate) fn find(&self, key: &str) -> Option<usize> {
        match &self.map {
            Some(m) => m.get(key).copied(),
            None => self.list.iter().rposition(|m| m.key == key),
        }
    }
    #[inline]
    pub(crate) fn is_last(&self, i: usize) -> bool {
        self.find(&self.list[i].key) == Some(i)
    }

    /// The members that count, with their index: for a repeated name only
    /// the last one.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (usize, &'m Member)> + '_ {
        self.list
            .iter()
            .enumerate()
            .filter(|(i, _)| self.is_last(*i))
    }
}
