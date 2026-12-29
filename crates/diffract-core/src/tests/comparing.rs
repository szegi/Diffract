use super::*;

#[test]
fn identical_documents_have_no_changes() {
    let c = run(r#"{"a":1,"b":[1,2]}"#, r#"{"b":[1,2],"a":1}"#, &opts());
    assert!(c.changes.is_empty());
    assert!(all_rows_paired(&c));
}

#[test]
fn reports_added_removed_modified() {
    let c = run(
        r#"{"name":"Ann","age":30,"address":{"city":"Oslo"},"hobbies":["a","b","c"]}"#,
        r#"{"name":"Ann","age":31,"address":{"city":"Bergen","zip":"5003"},"hobbies":["a","b"],"email":"x@y"}"#,
        &opts(),
    );
    let k = kinds(&c);
    assert!(k.contains(&("age".into(), "mod")));
    assert!(k.contains(&("address.city".into(), "mod")));
    assert!(k.contains(&("address.zip".into(), "add")));
    assert!(k.contains(&("hobbies[2]".into(), "rem")));
    assert!(k.contains(&("email".into(), "add")));
    assert_eq!(k.len(), 5);
    assert!(c.change_rows.iter().all(|row| row.is_some()));
}

#[test]
fn key_order_can_matter() {
    let mut o = opts();
    o.ignore_key_order = false;
    let c = run(r#"{"a":1,"b":2}"#, r#"{"b":2,"a":1}"#, &o);
    assert_eq!(kinds(&c), vec![("".to_string(), "ord")]);
}

#[test]
fn ignore_paths() {
    let mut o = opts();
    o.ignore_paths = vec!["metadata.id".into(), "items[*].updatedAt".into()];
    let c = run(
        r#"{"metadata":{"id":1,"v":1},"items":[{"n":1,"updatedAt":"x"}]}"#,
        r#"{"metadata":{"id":2,"v":1},"items":[{"n":1,"updatedAt":"y"}]}"#,
        &o,
    );
    assert!(c.changes.is_empty(), "{:?}", kinds(&c));
    let mut lines = c.printed.left.lines();
    assert!(lines.any(|l| l.owner == Owner::Ignored));
    // Ignored lines still align.
    assert!(all_rows_paired(&c));
}

#[test]
fn string_and_number_options() {
    let a = r#"{"s":"Hello ","n":1.0001,"z":null}"#;
    let b = r#"{"s":"hello","n":1.0002}"#;
    assert_eq!(run(a, b, &opts()).changes.len(), 3);
    let mut o = opts();
    o.ignore_case = true;
    o.trim_strings = true;
    o.number_tolerance = 0.001;
    o.null_equals_missing = true;
    let c = run(a, b, &o);
    assert!(c.changes.is_empty(), "{:?}", kinds(&c));
    // 1 and 1.0 are the same number even without tolerance.
    assert!(run("[1, 100]", "[1.0, 1e2]", &opts()).changes.is_empty());
}

#[test]
fn type_changes() {
    let c = run(r#"{"a":"1"}"#, r#"{"a":1}"#, &opts());
    assert!(c.changes[0].type_changed);
    let c = run(r#"{"a":[1]}"#, r#"{"a":{"0":1}}"#, &opts());
    assert_eq!(kinds(&c), vec![("a".to_string(), "mod")]);
}

#[test]
fn changes_have_source_spans() {
    let a = "{\n  \"a\": 1,\n  \"b\": 2\n}";
    let b = "{\"a\":1,\"b\":3}";
    let c = run(a, b, &opts());
    let ch = &c.changes[0];
    let (left, right) = (ch.left_span.unwrap(), ch.right_span.unwrap());
    let text = |doc: &'static str, s: Span| &doc[s.start as usize..s.end as usize];
    assert_eq!(text(a, left), "\"b\": 2");
    assert_eq!(text(b, right), "\"b\":3");
    assert_eq!(left.line, 3);
}

#[test]
fn numbers_beyond_f64_differ() {
    let o = opts();
    assert_eq!(
        changed(
            r#"{"id":9007199254740993}"#,
            r#"{"id":9007199254740992}"#,
            &o
        )
        .len(),
        1
    );
    assert_eq!(changed(r#"[1e400]"#, r#"[2e400]"#, &o).len(), 1);
    assert_eq!(changed(r#"[1.0,100,1e2]"#, r#"[1,1e2,100.0]"#, &o).len(), 0);
}

#[test]
fn text_that_decodes_is_not_the_content() {
    let o = opts();
    let c = run(
        r#"{"a":"{\"x\":1}","b":"aGVsbG8gd29ybGQgMTIz"}"#,
        r#"{"a":{"x":1},"b":"hello world 123"}"#,
        &o,
    );
    assert_eq!(c.changes.len(), 2, "{:?}", kinds(&c));
    assert_eq!(
        (c.changes[0].left_type, c.changes[0].right_type),
        (Some("string"), Some("object"))
    );
    assert_patch_roundtrip(r#"{"a":"{\"x\":1}"}"#, r#"{"a":{"x":1}}"#, &o);
}

#[test]
fn key_order_counts_everywhere_when_compared() {
    let mut o = opts();
    o.ignore_key_order = false;
    let (a, b) = (r#"[{"x":1,"y":2}]"#, r#"[{"y":2,"x":1}]"#);
    assert_eq!(changed(a, b, &o), vec![("[0]".to_string(), "ord")]);
    o.ignore_array_order = true;
    assert_eq!(changed(a, b, &o), vec![("[0]".to_string(), "ord")]);
    // Ignored properties have no say in it.
    o.ignore_paths = vec!["[*].x".into()];
    assert_eq!(changed(a, b, &o).len(), 0);
}

#[test]
fn long_values_show_where_they_differ() {
    let a = format!(r#"["{}A tail"]"#, "x".repeat(900));
    let b = format!(r#"["{}B tail"]"#, "x".repeat(900));
    let c = run(&a, &b, &opts());
    assert!(c.changes[0].left_value.as_ref().unwrap().contains("A tail"));
    assert_ne!(c.changes[0].left_value, c.changes[0].right_value);
}

#[test]
fn deltas_and_invisible_notes() {
    let c = run(
        r#"{"price":32.5,"eta":"2026-12-02T10:00:00Z","city":"Kraków","name":"Jan Kowalski"}"#,
        "{\"price\":39,\"eta\":\"2026-12-04T14:00:00Z\",\"city\":\"Krako\\u0301w\",\"name\":\"Jan\\u00a0Kowalski\"}",
        &opts(),
    );
    let get = |p: &str| c.changes.iter().find(|x| x.path() == p).unwrap();
    assert_eq!(get("price").delta.as_deref(), Some("+6.5, +20%"));
    assert_eq!(get("eta").delta.as_deref(), Some("+2 days 4 h"));
    assert!(get("city").invisible.as_ref().unwrap()[0].contains("U+0301"));
    assert_eq!(
        get("name").invisible.as_ref().unwrap()[0],
        "Modified: U+00A0 no-break space"
    );
    let mut o = opts();
    o.ignore_invisible = true;
    let c = run(
        r#"{"a":"Kraków","b":"x y"}"#,
        "{\"a\":\"Krako\\u0301w\",\"b\":\"x\\u00a0y\\u200b\"}",
        &o,
    );
    assert!(c.changes.is_empty(), "{:?}", kinds(&c));
}

#[test]
fn decodes_strings_before_comparing() {
    let a = r#"{"event":{"body":"{\"user\":{\"id\":7,\"role\":\"admin\"}}","token":"eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiI3Iiwicm9sZSI6ImFkbWluIn0.sig"}}"#;
    let b = r#"{"event":{"body":"{\"user\": {\"role\": \"owner\", \"id\": 7}}","token":"eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiI3Iiwicm9sZSI6Im93bmVyIn0.sig"}}"#;
    let sess = session(a, b, &opts());
    let paths: Vec<&str> = sess.cmp.changes.iter().map(|c| c.path()).collect();
    assert_eq!(
        paths,
        vec!["event.body.user.role", "event.token.payload.role"]
    );
    // Lines carry a badge where decoded content starts.
    let lines = sess.cmp.printed.left.lines();
    let badges: Vec<DecodeKind> = lines.filter_map(|l| l.decoded).collect();
    assert_eq!(badges, [DecodeKind::Json, DecodeKind::Jwt]);
    // The patch replaces the strings, so it applies to the real documents.
    let patch = sess.patch();
    assert!(
        patch.contains(r#""path": "/event/body", "value": "{\"user\": {"#),
        "{}",
        patch
    );
    assert!(!patch.contains("/user/role"), "{}", patch);
    // Decoding off: whole strings differ.
    let mut o = opts();
    o.decode_strings = false;
    let sess = session(a, b, &o);
    let paths: Vec<&str> = sess.cmp.changes.iter().map(|c| c.path()).collect();
    assert_eq!(paths, vec!["event.body", "event.token"]);
    // Formatting differences inside embedded JSON are not differences.
    let sess = session(r#"{"x":"{\"a\":1}"}"#, r#"{"x":"{ \"a\" : 1 }"}"#, &opts());
    assert_eq!(sess.counts.total(), 0);
}

#[test]
fn sort_rules_apply_before_comparing() {
    let a = r#"{"items":[{"sku":"B","at":"2026-01-02"},{"sku":"A","at":"2026-01-01"}]}"#;
    let b = r#"{"items":[{"sku":"A","at":"2026-01-01"},{"sku":"B","at":"2026-01-03"}]}"#;
    let mut o = opts();
    o.sort_rules = vec![sort_items("items", Some("sku"))];
    let s = session(a, b, &o);
    assert_eq!(s.counts.total(), 1);
    assert_eq!(s.cmp.changes[0].path(), "items[1].at");
    // Source spans still point at the original text (item B is first there).
    let span = s.cmp.changes[0].left_span.unwrap();
    assert!(a[..span.start as usize].ends_with(r#"{"sku":"B","#));
    // Without the rule the arrays compare by position.
    assert!(session(a, b, &opts()).counts.total() > 1);
    // A bad path is reported.
    o.sort_rules = vec![sort_items("a[", None)];
    let errors = session(a, b, &o).cmp.pattern_errors;
    assert!(errors[0].contains("sort rule"), "{:?}", errors);
}

#[test]
fn sort_rules_apply_to_a_document() {
    let mut o = opts();
    o.sort_rules = vec![sort_items("", None)];
    let sorted = transform("[3,1,2]", Transform::Sort, &o).unwrap();
    assert_eq!(sorted, "[\n  1,\n  2,\n  3\n]");
}
