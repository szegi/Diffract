//! The comparison options as the person sets them.

use diffract_core::sort::{SortAs, SortRule, SortTarget};
use diffract_core::{render, Display, Options};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OptionSettings {
    pub ignore_key_order: bool,
    pub sort_keys: bool,
    pub ignore_array_order: bool,
    pub detect_moves: bool,
    pub detect_renames: bool,
    pub array_match_key: String,
    pub ignore_case: bool,
    pub trim_strings: bool,
    pub null_equals_missing: bool,
    pub ignore_invisible: bool,
    pub decode_strings: bool,
    /// As typed; both `0.5` and `0,5` work.
    pub number_tolerance: String,
    /// One pattern per line.
    pub ignore_paths: String,
    pub sort_rules: Vec<SortRuleSettings>,
    pub lenient: bool,
    pub indent: Indent,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Indent {
    #[default]
    TwoSpaces,
    FourSpaces,
    Tabs,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SortRuleSettings {
    pub is_on: bool,
    pub target: RuleTarget,
    pub path: String,
    /// Empty sorts by the items themselves.
    pub field: String,
    pub sort_as: RuleSortAs,
    pub descending: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleTarget {
    #[default]
    Items,
    Keys,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleSortAs {
    #[default]
    Auto,
    Text,
    Number,
    Date,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterMode {
    #[default]
    Both,
    Keys,
    Values,
}

/// Which fields the diff views show.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldFilter {
    pub query: String,
    pub mode: FilterMode,
}

impl Default for OptionSettings {
    fn default() -> OptionSettings {
        OptionSettings {
            ignore_key_order: true,
            sort_keys: false,
            ignore_array_order: false,
            detect_moves: true,
            detect_renames: true,
            array_match_key: String::new(),
            ignore_case: false,
            trim_strings: false,
            null_equals_missing: false,
            ignore_invisible: false,
            decode_strings: true,
            number_tolerance: String::new(),
            ignore_paths: String::new(),
            sort_rules: Vec::new(),
            lenient: false,
            indent: Indent::default(),
        }
    }
}

impl Default for SortRuleSettings {
    fn default() -> SortRuleSettings {
        SortRuleSettings {
            is_on: true,
            target: RuleTarget::Items,
            path: String::new(),
            field: String::new(),
            sort_as: RuleSortAs::Auto,
            descending: false,
        }
    }
}

impl Indent {
    pub const ALL: [Indent; 3] = [Indent::TwoSpaces, Indent::FourSpaces, Indent::Tabs];

    pub fn label(self) -> &'static str {
        match self {
            Indent::TwoSpaces => "2 spaces",
            Indent::FourSpaces => "4 spaces",
            Indent::Tabs => "Tabs",
        }
    }

    /// Spaces per level; 0 means a tab.
    pub fn width(self) -> usize {
        match self {
            Indent::TwoSpaces => 2,
            Indent::FourSpaces => 4,
            Indent::Tabs => 0,
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Indent::TwoSpaces => "  ",
            Indent::FourSpaces => "    ",
            Indent::Tabs => "\t",
        }
    }
}

impl FilterMode {
    pub const ALL: [FilterMode; 3] = [FilterMode::Both, FilterMode::Keys, FilterMode::Values];

    pub fn label(self) -> &'static str {
        match self {
            FilterMode::Both => "Keys and values",
            FilterMode::Keys => "Keys",
            FilterMode::Values => "Values",
        }
    }
}

impl FilterMode {
    /// What has to contain the text.
    pub fn noun(self) -> &'static str {
        match self {
            FilterMode::Both => "property name or value",
            FilterMode::Keys => "property name",
            FilterMode::Values => "value",
        }
    }
}

impl From<FilterMode> for render::FilterMode {
    fn from(mode: FilterMode) -> render::FilterMode {
        match mode {
            FilterMode::Both => render::FilterMode::Both,
            FilterMode::Keys => render::FilterMode::Keys,
            FilterMode::Values => render::FilterMode::Values,
        }
    }
}

impl SortRuleSettings {
    fn to_core(&self) -> SortRule {
        let field = self.field.trim();
        SortRule {
            path: self.path.trim().to_string(),
            target: match self.target {
                RuleTarget::Keys => SortTarget::Keys,
                RuleTarget::Items => SortTarget::Items {
                    field: (!field.is_empty()).then(|| field.to_string()),
                },
            },
            sort_as: match self.sort_as {
                RuleSortAs::Auto => SortAs::Auto,
                RuleSortAs::Text => SortAs::Text,
                RuleSortAs::Number => SortAs::Number,
                RuleSortAs::Date => SortAs::Date,
            },
            descending: self.descending,
        }
    }
}

impl OptionSettings {
    pub fn to_core(&self, filter: &FieldFilter) -> Options {
        let match_key = self.array_match_key.trim();
        Options {
            ignore_key_order: self.ignore_key_order,
            ignore_array_order: self.ignore_array_order,
            array_match_key: (!match_key.is_empty()).then(|| match_key.to_string()),
            ignore_paths: self.ignore_paths.lines().map(String::from).collect(),
            ignore_case: self.ignore_case,
            trim_strings: self.trim_strings,
            number_tolerance: self.tolerance().unwrap_or(0.0),
            null_equals_missing: self.null_equals_missing,
            lenient: self.lenient,
            sort_rules: self.active_sort_rules().map(|r| r.to_core()).collect(),
            ignore_invisible: self.ignore_invisible,
            decode_strings: self.decode_strings,
            detect_moves: self.detect_moves,
            detect_renames: self.detect_renames,
            display: Display {
                sort_keys: self.sort_keys,
                indent: self.indent.width(),
                filter_query: filter.query.clone(),
                filter_mode: filter.mode.into(),
            },
        }
    }

    fn tolerance(&self) -> Option<f64> {
        let number = self.number_tolerance.trim().replace(',', ".");
        let number: f64 = number.parse().ok()?;
        (number.is_finite() && number > 0.0).then_some(number)
    }

    pub fn active_sort_rules(&self) -> impl Iterator<Item = &SortRuleSettings> {
        self.sort_rules.iter().filter(|rule| rule.is_on)
    }

    /// The ignore patterns without comments and empty lines.
    pub fn ignored_paths(&self) -> impl Iterator<Item = &str> {
        let lines = self.ignore_paths.lines().map(str::trim);
        lines.filter(|line| !line.is_empty() && !line.starts_with('#'))
    }

    pub fn ignore_path(&mut self, path: &str) {
        let mut lines: Vec<&str> = self.ignore_paths.lines().collect();
        lines.retain(|line| !line.trim().is_empty());
        if !lines.contains(&path) {
            lines.push(path);
        }
        self.ignore_paths = lines.join("\n");
    }

    /// Sort an array, changing the rule it already has.
    pub fn sort_array(&mut self, path: &str, field: &str) {
        let is_same = |r: &&mut SortRuleSettings| r.target == RuleTarget::Items && r.path == path;
        if let Some(rule) = self.sort_rules.iter_mut().find(is_same) {
            rule.field = field.to_string();
            rule.is_on = true;
        } else {
            self.sort_rules.push(SortRuleSettings {
                path: path.to_string(),
                field: field.to_string(),
                ..SortRuleSettings::default()
            });
        }
    }

    /// How many options differ from the defaults. Indentation does not
    /// change the result, so it does not count.
    pub fn changed_count(&self) -> usize {
        let d = OptionSettings::default();
        // Names every option, so that a new one is not forgotten here.
        let OptionSettings {
            ignore_key_order,
            sort_keys,
            ignore_array_order,
            detect_moves,
            detect_renames,
            array_match_key,
            ignore_case,
            trim_strings,
            null_equals_missing,
            ignore_invisible,
            decode_strings,
            number_tolerance,
            ignore_paths,
            lenient,
            sort_rules: _,
            indent: _,
        } = self;
        let changed = [
            *ignore_key_order != d.ignore_key_order,
            *sort_keys != d.sort_keys,
            *ignore_array_order != d.ignore_array_order,
            *detect_moves != d.detect_moves,
            *detect_renames != d.detect_renames,
            *array_match_key != d.array_match_key,
            *ignore_case != d.ignore_case,
            *trim_strings != d.trim_strings,
            *null_equals_missing != d.null_equals_missing,
            *ignore_invisible != d.ignore_invisible,
            *decode_strings != d.decode_strings,
            *number_tolerance != d.number_tolerance,
            *ignore_paths != d.ignore_paths,
            *lenient != d.lenient,
            self.active_sort_rules().next().is_some(),
        ];
        changed.into_iter().filter(|changed| *changed).count()
    }

    /// Everything that shapes the result, in words.
    pub fn describe(&self) -> Vec<String> {
        // Names every option, so that a new one is not forgotten here.
        let OptionSettings {
            ignore_key_order,
            // Only how the result looks.
            sort_keys: _,
            indent: _,
            ignore_array_order,
            detect_moves,
            detect_renames,
            array_match_key,
            ignore_case,
            trim_strings,
            null_equals_missing,
            ignore_invisible,
            decode_strings,
            number_tolerance: _,
            ignore_paths: _,
            sort_rules: _,
            lenient,
        } = self;
        let count =
            |n: usize, one: &str, many: &str| (n > 0).then(|| crate::format::counted(n, one, many));
        let when = |on: bool, text: &str| on.then(|| text.to_string());
        let match_key = array_match_key.trim();
        let tolerance = self.tolerance();
        [
            when(*ignore_key_order, "Property order ignored"),
            when(!ignore_key_order, "Property order compared"),
            when(*ignore_array_order, "Array order ignored"),
            (!match_key.is_empty()).then(|| format!("Items matched by {match_key}")),
            count(
                self.ignored_paths().count(),
                "ignored path",
                "ignored paths",
            ),
            count(self.active_sort_rules().count(), "sort rule", "sort rules"),
            when(*ignore_case, "Case ignored"),
            when(*trim_strings, "Outer spaces ignored"),
            when(*null_equals_missing, "Null equals missing"),
            when(*ignore_invisible, "Invisible characters ignored"),
            tolerance.map(|t| format!("Numbers within {t} equal")),
            when(!detect_moves, "Moves not detected"),
            when(!detect_renames, "Renames not detected"),
            when(!decode_strings, "Strings not decoded"),
            when(*lenient, "Comments allowed"),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_options_reach_the_engine() {
        let mut settings = OptionSettings {
            number_tolerance: " 0,5 ".into(),
            array_match_key: " id ".into(),
            ..OptionSettings::default()
        };
        settings.ignore_path("a.b");
        settings.ignore_path("a.b");
        settings.sort_array("items", "name");
        settings.sort_array("items", "sku");
        settings.sort_rules.push(SortRuleSettings {
            is_on: false,
            ..SortRuleSettings::default()
        });
        let core = settings.to_core(&FieldFilter::default());
        assert_eq!(core.number_tolerance, 0.5);
        assert_eq!(core.array_match_key.as_deref(), Some("id"));
        assert_eq!(core.ignore_paths, ["a.b"]);
        assert_eq!(core.sort_rules.len(), 1);
        assert!(
            matches!(&core.sort_rules[0].target, SortTarget::Items { field: Some(f) } if f == "sku")
        );
        assert_eq!(settings.changed_count(), 4);
        assert_eq!(
            settings.describe(),
            [
                "Property order ignored",
                "Items matched by id",
                "1 ignored path",
                "1 sort rule",
                "Numbers within 0.5 equal"
            ]
        );
    }

    #[test]
    fn the_defaults_are_the_engines_defaults() {
        let ours = OptionSettings::default().to_core(&FieldFilter::default());
        assert_eq!(format!("{ours:?}"), format!("{:?}", Options::default()));
        assert_eq!(OptionSettings::default().changed_count(), 0);
    }
}
