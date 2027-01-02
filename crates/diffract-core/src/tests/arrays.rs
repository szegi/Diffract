use super::*;

#[test]
fn array_order() {
    let a = r#"{"tags":["x","y","z"]}"#;
    let b = r#"{"tags":["z","x","y"]}"#;
    let c = run(a, b, &opts());
    assert!(!c.changes.is_empty());
    let mut o = opts();
    o.ignore_array_order = true;
    let c = run(a, b, &o);
    assert!(c.changes.is_empty());
    // Aligned view puts the right array in the left order.
    assert!(all_rows_paired(&c));
    assert_eq!(c.printed.right.line(2).unwrap().text.trim(), "\"x\",");
}

#[test]
fn unordered_reports_only_unmatched() {
    let mut o = opts();
    o.ignore_array_order = true;
    let c = run("[1,2,3,4]", "[4,5,1,2]", &o);
    let k = kinds(&c);
    assert_eq!(
        k,
        vec![("[2]".to_string(), "rem"), ("[1]".to_string(), "add")]
    );
    assert_patch_roundtrip("[1,2,3,4]", "[4,5,1,2]", &o);
}

#[test]
fn match_by_key() {
    let mut o = opts();
    o.array_match_key = Some("id".into());
    let a = r#"[{"id":1,"v":"a"},{"id":2,"v":"b"},{"id":3,"v":"c"}]"#;
    let b = r#"[{"id":3,"v":"c"},{"id":1,"v":"A"},{"id":4,"v":"d"}]"#;
    let c = run(a, b, &o);
    let k = kinds(&c);
    assert!(k.contains(&("[0].v".into(), "mod")));
    assert!(k.contains(&("[1]".into(), "rem")));
    assert!(k.contains(&("[2]".into(), "add")));
    assert_eq!(k.len(), 3);
    // The modified item lists both of its paths.
    let m = c
        .changes
        .iter()
        .find(|c| c.kind == ChangeKind::Modified)
        .unwrap();
    assert_eq!(m.right_path.as_deref(), Some("[1].v"));
    assert_patch_roundtrip(a, b, &o);
}

#[test]
fn ignore_paths_in_unordered_arrays() {
    let mut o = opts();
    o.ignore_array_order = true;
    o.ignore_paths = vec!["**.ts".into()];
    let c = run(
        r#"[{"a":1,"ts":1},{"a":2,"ts":2}]"#,
        r#"[{"a":2,"ts":9},{"a":1,"ts":8}]"#,
        &o,
    );
    assert!(c.changes.is_empty(), "{:?}", kinds(&c));
}

#[test]
fn ordered_array_inserts_are_minimal() {
    let c = run("[1,2,3,4,5]", "[1,2,9,3,4,5]", &opts());
    assert_eq!(kinds(&c), vec![("[2]".to_string(), "add")]);
    assert_patch_roundtrip("[1,2,3,4,5]", "[1,2,9,3,4,5]", &opts());
}

#[test]
fn unordered_pairs_similar_objects() {
    let mut o = opts();
    o.ignore_array_order = true;
    let a = r#"[{"sku":"A","qty":1,"p":2},{"sku":"B","qty":4,"p":3},{"sku":"C","qty":1,"p":9}]"#;
    let b = r#"[{"sku":"B","qty":6,"p":3},{"sku":"A","qty":1,"p":2},{"sku":"D","qty":1,"p":7}]"#;
    let c = run(a, b, &o);
    let k = kinds(&c);
    assert!(k.contains(&("[1].qty".into(), "mod")), "{:?}", k);
    assert!(k.contains(&("[2]".into(), "rem")), "{:?}", k);
    assert!(k.contains(&("[2]".into(), "add")), "{:?}", k);
    assert_eq!(k.len(), 3);
    assert_patch_roundtrip(a, b, &o);
}

#[test]
fn ordered_arrays_pair_only_similar_items() {
    let a = r#"[{"sku":"L","q":1,"p":1},{"sku":"M","q":4,"p":2},{"sku":"R","q":1,"p":9}]"#;
    let b = r#"[{"sku":"M","q":6,"p":2},{"sku":"L","q":1,"p":1},{"sku":"V","q":1,"p":7}]"#;
    let c = run(a, b, &opts());
    let k = kinds(&c);
    assert!(
        !k.iter().any(|(p, _)| p.ends_with(".sku")),
        "no item renamed into another: {:?}",
        k
    );
    assert_patch_roundtrip(a, b, &opts());
    // Scalars still pair up as changed values.
    let c = run(r#"["a","b","c"]"#, r#"["a","x","c"]"#, &opts());
    assert_eq!(kinds(&c), vec![("[1]".to_string(), "mod")]);
    // Similar objects pair even when another item was inserted before them.
    let c = run(
        r#"[{"id":1,"a":1,"b":2}]"#,
        r#"[{"id":0},{"id":1,"a":1,"b":3}]"#,
        &opts(),
    );
    let k = kinds(&c);
    assert!(
        k.contains(&("[0].b".into(), "mod")) && k.len() == 2,
        "{:?}",
        k
    );
}

#[test]
fn matching_ignores_what_is_ignored() {
    let item = |ts: &str, v: i32| {
        format!(
            r#"{{"name":"a","v":{},"t1":"{}","t2":"{}","t3":"{}"}}"#,
            v, ts, ts, ts
        )
    };
    let mut o = opts();
    o.ignore_paths = vec!["**.t1".into(), "**.t2".into(), "**.t3".into()];
    let c = changed(
        &format!("[{}]", item("x", 1)),
        &format!("[{}]", item("y", 2)),
        &o,
    );
    assert_eq!(c, vec![("[0].v".to_string(), "mod")]);
}

#[test]
fn one_identifier_is_one_item() {
    let c = changed(
        r#"[{"id":1,"a":1,"b":1,"c":1,"d":1},{"id":2,"a":7,"b":7,"c":7,"d":7}]"#,
        r#"[{"id":1,"a":2,"b":2,"c":2,"d":2},{"id":2,"a":7,"b":7,"c":7,"d":7}]"#,
        &opts(),
    );
    assert!(
        c.iter().all(|(_, k)| *k == "mod") && c.len() == 4,
        "{:?}",
        c
    );
}

fn kinds_of(c: &Comparison) -> Vec<(String, &'static str, Option<String>)> {
    c.changes
        .iter()
        .map(|ch| (ch.path().to_string(), ch.kind.code(), ch.right_path.clone()))
        .collect()
}

#[test]
fn detects_moves() {
    let a = r#"[{"id":"a","v":1},{"id":"b","v":2},{"id":"c","v":3},{"id":"d","v":4}]"#;
    let b = r#"[{"id":"b","v":2},{"id":"c","v":3},{"id":"d","v":4},{"id":"a","v":1}]"#;
    let c = run(a, b, &opts());
    assert_eq!(
        kinds_of(&c),
        vec![("[0]".to_string(), "mov", Some("[3]".to_string()))]
    );
    assert!(!c.changes[0].value_changed);
    assert_patch_roundtrip(a, b, &opts());
    // Moved lines never pair with each other.
    let is_moved = |line: usize| c.printed.left.line(line).unwrap().owner == Owner::Change(0);
    let mut paired = c.rows.iter().filter(|r| r.line(Side::Right).is_some());
    assert!(!paired.any(|r| r.line(Side::Left).is_some_and(is_moved)));
    // Moved and edited.
    let b2 = r#"[{"id":"b","v":2},{"id":"c","v":3},{"id":"d","v":4},{"id":"a","v":9}]"#;
    let c = run(a, b2, &opts());
    let k = kinds_of(&c);
    assert!(
        k.contains(&("[0]".to_string(), "mov", Some("[3]".to_string()))),
        "{:?}",
        k
    );
    assert!(
        k.contains(&("[0].v".to_string(), "mod", Some("[3].v".to_string()))),
        "{:?}",
        k
    );
    assert!(
        c.changes
            .iter()
            .find(|x| x.kind == ChangeKind::Moved)
            .unwrap()
            .value_changed
    );
    // Every line of the moved item sits on its own side, in one block.
    assert_eq!(
        c.rows
            .iter()
            .filter(|r| r.line(Side::Right).is_none())
            .count(),
        4
    );
    assert_eq!(
        c.rows
            .iter()
            .filter(|r| r.line(Side::Left).is_none())
            .count(),
        4
    );
    assert_patch_roundtrip(a, b2, &opts());
    // Scalars move too; turning detection off restores remove + add.
    let c = run("[1,2,3,4,5]", "[2,3,4,5,1]", &opts());
    assert_eq!(kinds(&c), vec![("[0]".to_string(), "mov")]);
    let mut o = opts();
    o.detect_moves = false;
    assert_eq!(run("[1,2,3,4,5]", "[2,3,4,5,1]", &o).changes.len(), 2);
}

#[test]
fn detects_renames() {
    let a =
        r#"{"userName":"maja","age":30,"address":{"city":"Krakow"},"enabled":true,"code":"X-77"}"#;
    let b = r#"{"user_name":"maja","age":30,"adress":{"city":"Krakow","zip":"31"},"active":true,"promo":"X-77"}"#;
    let c = run(a, b, &opts());
    let ren: Vec<(Option<String>, Option<String>, bool)> = c
        .changes
        .iter()
        .filter(|x| x.kind == ChangeKind::Renamed)
        .map(|x| (x.left_key.clone(), x.right_key.clone(), x.value_changed))
        .collect();
    assert!(
        ren.contains(&(Some("userName".into()), Some("user_name".into()), false)),
        "{:?}",
        ren
    );
    assert!(
        ren.contains(&(Some("address".into()), Some("adress".into()), true)),
        "{:?}",
        ren
    );
    assert!(
        ren.contains(&(Some("code".into()), Some("promo".into()), false)),
        "{:?}",
        ren
    );
    // true -> true under different names is too weak to call a rename.
    assert!(
        !ren.iter().any(|r| r.0.as_deref() == Some("enabled")),
        "{:?}",
        ren
    );
    // The nested change inside the renamed object has the new path on the right.
    assert!(c
        .changes
        .iter()
        .any(|x| x.kind == ChangeKind::Added && x.right_path.as_deref() == Some("adress.zip")));
    assert_patch_roundtrip(a, b, &opts());
    assert!(patch_to_string(&c.patch)
        .contains(r#""op": "move", "from": "/userName", "path": "/user_name""#));
    // Renamed with a changed scalar.
    let c = run(
        r#"{"firstName":"Ann"}"#,
        r#"{"first_name":"Anna"}"#,
        &opts(),
    );
    assert_eq!(c.changes.len(), 1);
    assert!(c.changes[0].value_changed && c.changes[0].kind == ChangeKind::Renamed);
    assert_patch_roundtrip(
        r#"{"firstName":"Ann"}"#,
        r#"{"first_name":"Anna"}"#,
        &opts(),
    );
    let mut o = opts();
    o.detect_renames = false;
    assert_eq!(
        run(r#"{"firstName":"Ann"}"#, r#"{"first_name":"Ann"}"#, &o)
            .changes
            .len(),
        2
    );
}

#[test]
fn renames_need_evidence() {
    let o = opts();
    for (a, b) in [
        (r#"{"line1":"a st"}"#, r#"{"line2":"b st"}"#),
        (r#"{"error_404":1}"#, r#"{"error_403":1}"#),
        (r#"{"width":100}"#, r#"{"timeout":100}"#),
    ] {
        assert!(changed(a, b, &o).iter().all(|(_, k)| *k != "ren"), "{}", a);
    }
    for (a, b) in [
        (r#"{"userName":"x"}"#, r#"{"user_name":"y"}"#),
        (r#"{"adress":"Main 1"}"#, r#"{"address":"Main 1"}"#),
        (r#"{"email":"a@b.com"}"#, r#"{"contact":"a@b.com"}"#),
    ] {
        assert!(changed(a, b, &o).iter().any(|(_, k)| *k == "ren"), "{}", a);
    }
}

/// Items are paired by their hashes, so equal ones with different hashes
/// would be reported as removed and added.
#[test]
fn equal_values_have_equal_hashes() {
    let values = [
        r#"[{"id":null}]"#,
        r#"[{"id":3}]"#,
        "[{}]",
        "[]",
        r#"[{"id":3,"a":1},{"a":2}]"#,
        r#"[{"a":1},{"a":2}]"#,
        r#"[{"a":2},{"a":1}]"#,
        r#"[{"id":null,"a":1},{"a":2}]"#,
        r#"[[{"id":3,"a":" X"}]]"#,
        r#"[[{"a":"x"}]]"#,
        "[1,2]",
        "[2,1]",
        "[1.0,2.01]",
        r#"{"a":[{"id":null}],"b":null}"#,
        r#"{"a":[{}]}"#,
    ];
    let nodes: Vec<_> = values.iter().map(|v| parse(v, true).unwrap()).collect();
    for bits in 0..64 {
        let is_on = |bit: u32| bits & (1 << bit) != 0;
        let o = Options {
            array_match_key: is_on(0).then(|| "id".into()),
            null_equals_missing: is_on(1),
            ignore_paths: is_on(2).then(|| "**.id".into()).into_iter().collect(),
            ignore_array_order: is_on(3),
            ignore_case: is_on(4),
            trim_strings: is_on(4),
            number_tolerance: if is_on(5) { 0.1 } else { 0.0 },
            ..opts()
        };
        let (cmp, _) = crate::diff::Cmp::new(&o);
        for (l, left) in nodes.iter().zip(values) {
            for (r, right) in nodes.iter().zip(values) {
                if cmp.equal(l, r, &mut Vec::new(), &mut Vec::new()) {
                    let hash = |node| cmp.hash(node, &mut Vec::new());
                    assert_eq!(hash(l), hash(r), "{left} and {right} under {o:?}");
                }
            }
        }
    }
}

#[test]
fn a_null_match_key_is_no_difference_when_null_equals_missing() {
    let o = Options {
        array_match_key: Some("id".into()),
        null_equals_missing: true,
        ..opts()
    };
    let c = run(r#"[[{"id":null,"a":1}]]"#, r#"[[5],[{"a":1}]]"#, &o);
    assert_eq!(kinds(&c), [("[0]".to_string(), "add")]);
}

#[test]
fn many_similar_items_pair_without_an_identifier() {
    let list = |price: usize| {
        let item = |i: usize| {
            format!(
                r#"{{"k":{},"a":{},"c":1,"n":{}}}"#,
                i % 20,
                i % 30,
                i * 2 + price
            )
        };
        format!("[{}]", (0..2100).map(item).collect::<Vec<_>>().join(","))
    };
    let options = Options {
        ignore_array_order: true,
        ..opts()
    };
    let c = run(&list(0), &list(1), &options);
    assert!(c.changes.iter().all(|c| c.kind == ChangeKind::Modified));
    assert_eq!(c.changes.len(), 2100);
}
