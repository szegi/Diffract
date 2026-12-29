#[derive(Debug, Clone)]
pub struct Options {
    /// Object keys may appear in any order (no "reordered" changes).
    pub ignore_key_order: bool,
    /// Print both documents with keys sorted alphabetically.
    pub sort_keys: bool,
    /// Array items may appear in any order.
    pub ignore_array_order: bool,
    /// Pair array items that are objects by this property, wherever they sit.
    pub array_match_key: Option<String>,
    /// Paths to skip (one pattern per entry).
    pub ignore_paths: Vec<String>,
    pub ignore_case: bool,
    pub trim_strings: bool,
    /// Numbers within this absolute difference are equal.
    pub number_tolerance: f64,
    /// A property set to null is the same as a missing property.
    pub null_equals_missing: bool,
    /// Accept comments and trailing commas.
    pub lenient: bool,
    /// Spaces per indent level; 0 means a tab.
    pub indent: usize,
    /// Display filter: show only fields whose key and/or value contains this.
    pub filter_query: String,
    pub filter_mode: crate::render::FilterMode,
    /// Sorting applied to both documents before they are compared.
    pub sort_rules: Vec<crate::sort::SortRule>,
    /// Strings that look the same (invisible characters, Unicode
    /// composition) are equal.
    pub ignore_invisible: bool,
    /// Compare JSON, JWT and base64 found inside strings structurally.
    pub decode_strings: bool,
    /// Report array items that changed position as moved.
    pub detect_moves: bool,
    /// Report properties whose name changed as renamed.
    pub detect_renames: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            ignore_key_order: true,
            sort_keys: false,
            ignore_array_order: false,
            array_match_key: None,
            ignore_paths: Vec::new(),
            ignore_case: false,
            trim_strings: false,
            number_tolerance: 0.0,
            null_equals_missing: false,
            lenient: false,
            indent: 2,
            filter_query: String::new(),
            filter_mode: crate::render::FilterMode::Both,
            sort_rules: Vec::new(),
            ignore_invisible: false,
            decode_strings: true,
            detect_moves: true,
            detect_renames: true,
        }
    }
}
