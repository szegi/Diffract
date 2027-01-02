use super::*;

#[test]
fn rows_pair_modified_and_stack_added() {
    let c = run(r#"{"a":1,"b":2}"#, r#"{"a":5,"b":2,"c":{"d":1}}"#, &opts());
    // a modified: one paired row. c added: 3 lines right only.
    let is_changed = |line: usize| c.printed.left.line(line).unwrap().owner.change().is_some();
    let paired = c.rows.iter().filter(|r| r.line(Side::Right).is_some());
    assert_eq!(
        paired
            .filter(|r| r.line(Side::Left).is_some_and(is_changed))
            .count(),
        1
    );
    assert_eq!(
        c.rows
            .iter()
            .filter(|r| r.line(Side::Left).is_none())
            .count(),
        3
    );
}

#[test]
fn inline_view_lists_shared_lines_once() {
    let s = session(
        r#"{"a":1,"b":[1,2]}"#,
        r#"{"a":2,"b":[1,2],"c":true}"#,
        &opts(),
    );
    let sides: Vec<Option<Side>> = (0..s.inline_count())
        .filter_map(|index| s.inline_line(index))
        .map(|line| line.only)
        .collect();
    let (left, right) = (Some(Side::Left), Some(Side::Right));
    assert_eq!(
        sides,
        [None, left, right, None, None, None, None, right, None]
    );
    assert_eq!(s.change_inline(0), Some(1));
    let text = s.inline_text();
    assert!(text.contains("-   \"a\": 1,"), "{}", text);
    assert!(text.contains("+   \"a\": 2,"), "{}", text);
    assert!(text.contains("+   \"c\": true"), "{}", text);
}

#[test]
fn inline_text_marks_only_differences() {
    let s = session(
        r#"{"a":1,"t":"x"}"#,
        r#"{"a":1,"t":"y","z":1}"#,
        &Options {
            ignore_paths: vec!["t".into()],
            ..opts()
        },
    );
    let t = s.inline_text();
    let marked: Vec<&str> = t
        .lines()
        .filter(|l| l.starts_with(['+', '-']) && !l.starts_with("+++") && !l.starts_with("---"))
        .collect();
    assert_eq!(marked.len(), 1, "{}", t);
}

fn shown(c: &Comparison, side: Side) -> String {
    let lines: Vec<&str> = c.printed[side].lines().map(|line| line.text).collect();
    lines.join("\n")
}

#[test]
fn field_filter_keeps_structure() {
    let a = r#"{"orderId":"A1","customer":{"name":"Maja","address":{"city":"Krakow","zip":"31"}},"items":[{"sku":"LAMP","qty":1},{"sku":"MUG","qty":4}],"note":"call Maja"}"#;
    let b = r#"{"orderId":"A1","customer":{"name":"Maja K","address":{"city":"Gdansk","zip":"31"}},"items":[{"sku":"LAMP","qty":2},{"sku":"MUG","qty":4}],"note":"x"}"#;
    // Keys: "city" keeps customer > address > city only.
    let mut o = opts();
    o.display.filter_query = "CITY".into();
    o.display.filter_mode = render::FilterMode::Keys;
    let c = run(a, b, &o);
    assert_eq!(
        shown(&c, Side::Left),
        "{\n  \"customer\": {\n    \"address\": {\n      \"city\": \"Krakow\"\n    }\n  }\n}"
    );
    parse(&shown(&c, Side::Right), false).expect("filtered output stays valid JSON");
    let visible: Vec<_> = c
        .changes
        .iter()
        .enumerate()
        .filter(|(i, _)| !c.hidden[*i])
        .map(|(_, ch)| ch.path().to_string())
        .collect();
    assert_eq!(visible, vec!["customer.address.city".to_string()]);

    // A key match shows the whole subtree.
    o.display.filter_query = "address".into();
    let c = run(a, b, &o);
    assert!(shown(&c, Side::Left).contains("\"zip\""));

    // Values: partial, case-insensitive, in arrays the matching item keeps its index.
    o.display.filter_query = "mug".into();
    o.display.filter_mode = render::FilterMode::Values;
    let c = run(a, b, &o);
    let l = shown(&c, Side::Left);
    assert!(
        l.contains("\"sku\": \"MUG\"") && !l.contains("LAMP") && !l.contains("qty"),
        "{}",
        l
    );
    parse(&l, false).unwrap();

    // Both: "maja" matches the name value and the note value.
    o.display.filter_query = "maja".into();
    o.display.filter_mode = render::FilterMode::Both;
    let c = run(a, b, &o);
    let l = shown(&c, Side::Left);
    assert!(
        l.contains("\"name\"") && l.contains("\"note\"") && !l.contains("orderId"),
        "{}",
        l
    );
    // "note" changed to "x" on the right, which no longer matches: still listed, from the left.
    assert!(c
        .changes
        .iter()
        .enumerate()
        .any(|(i, ch)| ch.path() == "note" && !c.hidden[i]));

    // Nothing matches: empty documents, every change hidden.
    o.display.filter_query = "zzz".into();
    let c = run(a, b, &o);
    assert!(c.printed.left.line_count() == 0 && c.rows.is_empty());
    assert!(c.hidden.iter().all(|h| *h));
    let s = session(a, b, &o);
    assert_eq!(s.counts.total(), 0);
    assert_eq!(s.hidden_count(), s.cmp.changes.len());
}

#[test]
fn shown_text_keeps_strings_as_strings() {
    let a = r#"{"payload":"{\"x\":1}","n":1}"#;
    let s = session(a, r#"{"payload":"{\"x\":2}","n":1}"#, &opts());
    let t = s.shown_text(Side::Left);
    assert_eq!(crate::json::raw_json(&parse(&t, false).unwrap()), a);
}

#[test]
fn repeated_differences_form_groups() {
    let mut a = String::from("{\"items\":[");
    let mut b = String::from("{\"items\":[");
    for i in 0..10 {
        if i > 0 {
            a.push(',');
            b.push(',');
        }
        a.push_str(&format!(r#"{{"id":{},"price":{},"status":"ok"}}"#, i, i));
        let price = if i % 2 == 0 { i + 100 } else { i };
        let status = if i < 3 {
            "1".to_string()
        } else {
            "\"ok\"".to_string()
        };
        b.push_str(&format!(
            r#"{{"id":{},"price":{},"status":{}}}"#,
            i, price, status
        ));
    }
    a.push_str("]}");
    b.push_str("]}");
    let s = session(&a, &b, &opts());
    let price = s.groups.of(0).unwrap();
    let group = s.groups.get(price);
    assert_eq!(group.path, "items[*].price");
    assert_eq!((group.container(), group.noun()), ("items[*]", "items"));
    assert_eq!(group.items, Sides::new(10, 10));
    let members = (0..s.cmp.changes.len()).filter(|&i| s.groups.of(i) == Some(price));
    assert_eq!(members.count(), 5);

    let arrays = s.arrays().listed;
    assert_eq!(arrays.len(), 1);
    assert_eq!((arrays[0].left, arrays[0].right), (Some(10), Some(10)));
    let table = s.table(&arrays[0].id()).unwrap();
    let changed = Arrangement {
        changed_only: true,
        ..Arrangement::default()
    };
    assert_eq!(table.arrange(changed).len(), 6);
    assert_eq!(table.row_of_change(0), Some(0));
    let nowhere = ArrayId {
        side: Side::Left,
        path: "nope".into(),
    };
    assert!(s.table(&nowhere).is_none());
}

#[test]
fn a_property_named_like_an_array_does_not_confuse_groups() {
    let list = |value: u32| {
        let item = format!(r#"{{"x[*]\"y":{value}}}"#);
        format!(r#"{{"items":[{item},{item},{item}]}}"#)
    };
    let s = session(&list(1), &list(2), &opts());
    let group = s.groups.get(s.groups.of(0).unwrap());
    assert_eq!(group.items.left, 3);
    assert_eq!(group.container(), "items[*]");
}

#[test]
fn lines_shown_side_by_side_belong_together() {
    let list = |with_null: bool, from: usize| {
        let item = |i: usize| match with_null {
            true => format!(r#"{{"k":{},"z":null,"v":"a"}}"#, i + from),
            false => format!(r#"{{"k":{},"v":"a"}}"#, i + from),
        };
        format!("[{}]", (0..3000).map(item).collect::<Vec<_>>().join(","))
    };
    let options = Options {
        null_equals_missing: true,
        ..opts()
    };
    let c = run(&list(true, 0), &list(false, 100_000), &options);
    let name = |side: Side, line: usize| {
        let text = c.printed[side].line(line).unwrap().text.trim().to_string();
        text.split(':')
            .next()
            .unwrap()
            .trim_end_matches(',')
            .to_string()
    };
    for row in &c.rows {
        if let (Some(left), Some(right)) = (row.line(Side::Left), row.line(Side::Right)) {
            assert_eq!(name(Side::Left, left), name(Side::Right, right));
        }
    }
}

#[test]
fn another_layout_needs_no_new_comparison() {
    let (a, b) = (
        r#"{"b":{"x":1},"a":[{"id":1,"v":1},{"id":2,"v":2}]}"#,
        r#"{"a":[{"id":1,"v":5},{"id":2,"v":6}],"b":{"x":2}}"#,
    );
    let mut options = opts();
    let first = compare(a, b, &options);
    for (query, sort_keys, indent) in [("v", false, 2), ("", true, 0), ("x", true, 4)] {
        options.display = Display {
            filter_query: query.into(),
            sort_keys,
            indent,
            ..Display::default()
        };
        assert!(first
            .session
            .as_ref()
            .unwrap()
            .options()
            .compares_like(&options));
        let again = first.displayed(&options.display).session.unwrap();
        let fresh = session(a, b, &options);
        assert_eq!(again.inline_text(), fresh.inline_text());
        assert_eq!(again.cmp.hidden, fresh.cmp.hidden);
        assert_eq!(again.counts.total(), fresh.counts.total());
        assert_eq!(again.shown_text(Side::Right), fresh.shown_text(Side::Right));
    }
    options.ignore_case = true;
    let session = first.session.unwrap();
    assert!(!session.options().compares_like(&options));
}

#[test]
fn a_stopped_comparison_has_no_result() {
    let stop = std::sync::atomic::AtomicBool::new(true);
    assert!(compare_unless(&stop, "[1]", "[2]", &opts()).is_none());
}

#[test]
fn of_a_repeated_name_the_last_one_is_marked() {
    let c = run(r#"{"a":1,"b":0,"a":2}"#, r#"{"b":0,"a":3}"#, &opts());
    let marked: Vec<&str> = c
        .printed
        .left
        .lines()
        .filter(|line| line.owner.change().is_some())
        .map(|line| line.text.trim())
        .collect();
    assert_eq!(marked, [r#""a": 2"#]);
}
