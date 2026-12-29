use std::collections::HashSet;

use crate::json::{Node, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterMode {
    Both,
    Keys,
    Values,
}

/// Which nodes of one document survive a field filter. Nodes are identified
/// by address, so a `Filter` is only valid for the tree it was built from.
#[derive(Default)]
pub struct Filter {
    keep: HashSet<usize>,
    /// Nodes whose key matched: shown with everything inside them.
    whole: HashSet<usize>,
    pub matches: usize,
}

impl Filter {
    /// Case-insensitive partial match on property names and/or scalar values.
    pub fn build(root: &Node, query: &str, mode: FilterMode) -> Filter {
        let mut f = Filter::default();
        let q = query.trim().to_lowercase();
        if !q.is_empty() {
            f.mark(root, None, &q, mode);
        }
        f
    }

    fn mark(&mut self, n: &Node, key: Option<&str>, q: &str, mode: FilterMode) -> bool {
        let id = n as *const Node as usize;
        if mode != FilterMode::Values {
            if let Some(k) = key {
                if k.to_lowercase().contains(q) {
                    self.keep.insert(id);
                    self.whole.insert(id);
                    self.matches += 1;
                    return true;
                }
            }
        }
        let hit = match &n.value {
            Value::Array(items) => {
                let mut any = false;
                for it in items {
                    any |= self.mark(it, None, q, mode);
                }
                any
            }
            Value::Object(members) => {
                let mut any = false;
                for m in members {
                    any |= self.mark(&m.node, Some(&m.key), q, mode);
                }
                any
            }
            _ if mode == FilterMode::Keys => false,
            Value::String(s) => {
                let hit = s.to_lowercase().contains(q);
                self.matches += hit as usize;
                hit
            }
            Value::Number(x) => {
                let hit = x.raw.to_lowercase().contains(q);
                self.matches += hit as usize;
                hit
            }
            Value::Bool(b) => {
                let hit = (if *b { "true" } else { "false" }).contains(q);
                self.matches += hit as usize;
                hit
            }
            Value::Null => {
                let hit = "null".contains(q);
                self.matches += hit as usize;
                hit
            }
        };
        if hit {
            self.keep.insert(id);
        }
        hit
    }

    #[inline]
    pub(super) fn keeps(&self, n: &Node) -> bool {
        self.keep.contains(&(n as *const Node as usize))
    }

    #[inline]
    pub(super) fn whole(&self, n: &Node) -> bool {
        self.whole.contains(&(n as *const Node as usize))
    }
}
