//! The comparison as a Markdown document.

use diffract_core::{Change, ChangeKind, Session, Side};

use crate::format::counted;
use crate::model::labels::{change_label, path_label};
use crate::model::{FilterMode, Model, RuleTarget, SortRuleSettings};

pub fn build(model: &Model, session: &Session) -> String {
    let mut lines = vec!["# JSON comparison report".to_string(), String::new()];
    for side in Side::BOTH {
        let document = &model.documents[side];
        let name = document.source.as_ref().map(|s| s.name.as_str());
        let size = counted(document.editor.line_count(), "line", "lines");
        let name = name.unwrap_or("pasted text");
        lines.push(format!("- {}: {name} ({size})", side.name()));
    }
    let now = jiff::Zoned::now().strftime("%Y-%m-%d %H:%M:%S");
    lines.push(format!("- Generated: {now}"));
    add_summary(&mut lines, session);
    add_options(&mut lines, model);
    add_differences(&mut lines, session);
    lines.join("\n") + "\n"
}

fn heading(lines: &mut Vec<String>, title: &str) {
    lines.extend([String::new(), format!("## {title}"), String::new()]);
}

fn add_summary(lines: &mut Vec<String>, session: &Session) {
    heading(lines, "Summary");
    let titles = "| Added | Removed | Changed | Moved | Renamed | Reordered | Total |";
    lines.push(titles.into());
    lines.push("|---:|---:|---:|---:|---:|---:|---:|".into());
    let kinds = [
        ChangeKind::Added,
        ChangeKind::Removed,
        ChangeKind::Modified,
        ChangeKind::Moved,
        ChangeKind::Renamed,
        ChangeKind::Reordered,
    ];
    let counts = &session.counts;
    let mut cells: Vec<String> = kinds.map(|kind| counts.get(kind).to_string()).into();
    cells.push(counts.total().to_string());
    lines.push(format!("| {} |", cells.join(" | ")));
}

fn add_options(lines: &mut Vec<String>, model: &Model) {
    heading(lines, "Options");
    let options = &model.settings.options;
    // These two are written out below.
    let is_listed = |text: &String| text.contains(" ignored path") || text.contains(" sort rule");
    let described = options.describe().into_iter();
    lines.extend(
        described
            .filter(|text| !is_listed(text))
            .map(|text| format!("- {text}")),
    );
    let ignored: Vec<String> = options.ignored_paths().map(code).collect();
    if !ignored.is_empty() {
        lines.push(format!("- Ignored paths: {}", ignored.join(", ")));
    }
    lines.extend(options.active_sort_rules().map(describe_rule));
    let query = model.filter_query.trim();
    if !query.is_empty() {
        let what = match model.settings.filter_mode {
            FilterMode::Both => "keys and values",
            FilterMode::Keys => "keys",
            FilterMode::Values => "values",
        };
        lines.push(format!("- Field filter: {what} containing {}", code(query)));
    }
}

fn describe_rule(rule: &SortRuleSettings) -> String {
    let path = match rule.path.trim() {
        "" => code("$"),
        path => code(path),
    };
    if rule.target == RuleTarget::Keys {
        let order = if rule.descending { "Z to A" } else { "A to Z" };
        return format!("- Sorted properties of {path} {order}");
    }
    let by = match rule.field.trim() {
        "" => "item value".to_string(),
        field => code(field),
    };
    let order = if rule.descending {
        "descending"
    } else {
        "ascending"
    };
    let sort_as = format!("{:?}", rule.sort_as).to_lowercase();
    format!("- Sorted {path} by {by} ({sort_as}, {order})")
}

fn add_differences(lines: &mut Vec<String>, session: &Session) {
    heading(lines, "Differences");
    let changes = session.cmp.changes.iter().zip(&session.cmp.hidden);
    let shown: Vec<&Change> = changes
        .filter(|(_, hidden)| !**hidden)
        .map(|(change, _)| change)
        .collect();
    if shown.is_empty() {
        lines.push("No differences.".into());
        return;
    }
    lines.push("| # | Path | Change | Original | Modified |".into());
    lines.push("|---:|---|---|---|---|".into());
    let value = |value: &Option<String>| value.as_deref().map(code).unwrap_or_default();
    for (index, change) in shown.into_iter().enumerate() {
        lines.push(format!(
            "| {} | {} | {} | {} | {} |",
            index + 1,
            code(path_label(change.path())),
            describe(change),
            value(&change.left_value),
            value(&change.right_value)
        ));
    }
}

fn describe(change: &Change) -> String {
    let label = change_label(change);
    let text = |text: &Option<String>| text.clone().unwrap_or_default();
    if let Some(notes) = &change.invisible {
        return format!("{label}: {}", notes.join("; "));
    }
    match (change.kind, &change.delta) {
        (ChangeKind::Moved, _) => {
            let place = text(&change.right_path);
            format!("{label} to {}", code(path_label(&place)))
        }
        (ChangeKind::Renamed, _) => format!("{label} to {}", code(&text(&change.right_key))),
        (_, Some(delta)) => format!("{label} ({delta})"),
        _ => label.to_string(),
    }
}

/// Inline code that is safe in a table cell.
fn code(text: &str) -> String {
    let text = text.replace('`', "'").replace('|', "\\|");
    let text: Vec<&str> = text.split(['\r', '\n']).filter(|s| !s.is_empty()).collect();
    format!("`{}`", text.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Comparison, Content, Document};
    use std::sync::atomic::AtomicBool;

    #[test]
    fn lists_differences_in_a_table() {
        let texts = [
            r#"{"a|b": 1, "same": 0}"#,
            r#"{"a|b": 3, "same": 0, "new": "x\ny"}"#,
        ];
        let mut model = Model::default();
        for (side, text) in Side::BOTH.into_iter().zip(texts) {
            model.documents[side] = Document::new(Content {
                text: text.into(),
                ..Content::default()
            });
        }
        model.settings.options.sort_array("items", "id");
        let stop = AtomicBool::new(false);
        let comparison = Comparison::run(&stop, texts[0], texts[1], model.inputs()).unwrap();
        let report = build(&model, comparison.session().unwrap());
        assert!(report.contains("| 1 | 0 | 1 | 0 | 0 | 0 | 2 |"), "{report}");
        assert!(
            report.contains(r#"| 1 | `["a\|b"]` | Changed (+2"#),
            "{report}"
        );
        assert!(report.contains("- Sorted `items` by `id` (auto, ascending)"));
    }
}
