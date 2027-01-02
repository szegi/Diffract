use std::collections::HashMap;

use super::*;
use crate::diff::Options;
use crate::json::{parse, Node, ParseOptions};
use crate::side::Sides;

fn p(s: &str) -> Node {
    parse(s, ParseOptions::default()).unwrap()
}

fn table_for(l: &str, r: &str, o: &Options, path: &str) -> Table {
    let trees = Sides::new(p(l), p(r));
    let comparison = crate::compare_nodes(&trees.left, &trees.right, o);
    let id = ArrayId {
        side: Side::Left,
        path: path.into(),
    };
    build(&trees, o, &comparison, &id).unwrap()
}

fn sorted(t: &Table, column: usize, descending: bool) -> Vec<usize> {
    let sort = Some(SortBy { column, descending });
    t.arrange(Arrangement {
        sort,
        changed_only: false,
    })
}

#[test]
fn builds_paired_rows() {
    let l = r#"{"items":[{"id":1,"n":"a","q":1},{"id":2,"n":"b","q":2},{"id":3,"n":"c","q":3}]}"#;
    let r =
        r#"{"items":[{"id":1,"n":"a","q":1},{"id":3,"n":"C","q":3,"x":1},{"id":4,"n":"d","q":4}]}"#;
    let t = table_for(l, r, &Options::default(), "items");
    assert_eq!(t.columns, vec!["id", "n", "q", "x"]);
    let st: Vec<(RowStatus, Option<usize>, Option<usize>)> =
        t.rows.iter().map(|r| (r.status, r.left, r.right)).collect();
    assert_eq!(
        st,
        vec![
            (RowStatus::Same, Some(0), Some(0)),
            (RowStatus::Removed, Some(1), None),
            (RowStatus::Changed, Some(2), Some(1)),
            (RowStatus::Added, None, Some(2))
        ]
    );
    // The changed cell links to its change.
    let row = &t.rows[2];
    assert!(row.cells[1].change.is_some() && row.cells[0].change.is_none());
    assert_eq!(row.cells[1].left.as_deref(), Some("\"c\""));
    assert_eq!(row.cells[1].right.as_deref(), Some("\"C\""));
    // Sorting by id descending; filter to changed rows.
    let ids: Vec<Option<&str>> = sorted(&t, 0, true)
        .into_iter()
        .map(|i| t.rows[i].cells[0].current())
        .collect();
    assert_eq!(ids, vec![Some("4"), Some("3"), Some("2"), Some("1")]);
    let changed = t.arrange(Arrangement {
        changed_only: true,
        ..Arrangement::default()
    });
    assert_eq!(changed, [1, 2, 3]);
}

#[test]
fn unordered_and_moved_rows_pair_correctly() {
    let l = r#"[{"k":"a","v":1},{"k":"b","v":2}]"#;
    let r = r#"[{"k":"b","v":2},{"k":"a","v":1}]"#;
    let o = Options {
        ignore_array_order: true,
        ..Options::default()
    };
    let t = table_for(l, r, &o, "");
    assert!(
        t.rows.iter().all(|r| r.status == RowStatus::Same),
        "{:?}",
        t.rows.iter().map(|r| (r.left, r.right)).collect::<Vec<_>>()
    );
    assert!(t.rows.iter().all(|r| r.cells[0].left == r.cells[0].right));
    // Ordered: the move is detected and the rows pair up.
    let l = r#"[{"k":"a","v":1},{"k":"b","v":2},{"k":"c","v":3}]"#;
    let r = r#"[{"k":"b","v":2},{"k":"c","v":3},{"k":"a","v":1}]"#;
    let o = Options::default();
    let t = table_for(l, r, &o, "");
    assert_eq!(t.rows.len(), 3);
    assert!(t
        .rows
        .iter()
        .any(|r| r.status == RowStatus::Moved && r.left == Some(0) && r.right == Some(2)));
}

#[test]
fn any_column_sorts_without_panicking() {
    // Version strings, words that parse as numbers, dates and numbers mixed.
    let pool = [
        "1.4",
        "1.12",
        "2.1.3",
        "1.10.2",
        "2.0.0-rc1",
        "NaN",
        "inf",
        "-5",
        "-3",
        "-4a",
        "2026-01-02",
        "10",
        "",
    ];
    let mut seed = 7u64;
    for n in [21, 40, 60, 200] {
        for _ in 0..50 {
            let items: Vec<String> = (0..n)
                .map(|_| {
                    seed = seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    format!("{{\"v\":\"{}\"}}", pool[(seed >> 33) as usize % pool.len()])
                })
                .collect();
            let src = format!("[{}]", items.join(","));
            let t = table_for(&src, &src, &Options::default(), "");
            sorted(&t, 0, true);
            sorted(&t, 0, false);
        }
    }
    let t = table_for(
        r#"[{"v":"1.10.2"},{"v":"1.9"},{"v":"1.4"}]"#,
        r#"[{"v":"1.10.2"},{"v":"1.9"},{"v":"1.4"}]"#,
        &Options::default(),
        "",
    );
    assert_eq!(sorted(&t, 0, false), vec![2, 1, 0]);
}

#[test]
fn nested_arrays_follow_their_parent() {
    let l = r#"{"orders":[{"id":1,"a":1,"b":2,"c":9,"lines":[{"sku":"LAMP","q":1,"z":1}]},{"id":2,"a":3,"b":4,"c":8,"lines":[{"sku":"MUG","q":4,"z":1}]}]}"#;
    let r = r#"{"orders":[{"id":2,"a":3,"b":4,"c":8,"lines":[{"sku":"MUG","q":4,"z":1}]},{"id":1,"a":1,"b":2,"c":9,"lines":[{"sku":"LAMP","q":5,"z":1}]}]}"#;
    let keyed = Options {
        array_match_key: Some("id".into()),
        ..Options::default()
    };
    for o in [keyed, Options::default()] {
        let t = table_for(l, r, &o, "orders[0].lines");
        assert_eq!(t.rows.len(), 1);
        let q = &t.rows[0].cells[1];
        assert_eq!(
            (q.left.as_deref(), q.right.as_deref()),
            (Some("1"), Some("5"))
        );
        assert!(q.change.is_some());
    }
    // A renamed array is one array.
    let l = r#"{"itemList":[{"id":1,"p":1},{"id":2,"p":2}]}"#;
    let r = r#"{"item_list":[{"id":1,"p":1},{"id":2,"p":3}]}"#;
    let t = table_for(l, r, &Options::default(), "itemList");
    assert_eq!(
        t.rows.iter().map(|r| r.status).collect::<Vec<_>>(),
        vec![RowStatus::Same, RowStatus::Changed]
    );
    let moved = HashMap::from([("itemList".to_string(), "item_list".to_string())]);
    let a = arrays(&Sides::new(p(l), p(r)), &moved, 100).listed;
    assert_eq!(a.len(), 1);
    assert_eq!((a[0].id().path.as_str(), a[0].right), ("itemList", Some(2)));
}

#[test]
fn lists_arrays() {
    let l = p(r#"{"a":[{"x":1}],"b":{"c":[{"y":1},{"y":2}]},"d":[1,2]}"#);
    let r = p(r#"{"a":[{"x":1},{"x":2},{"x":3}]}"#);
    let a = arrays(&Sides::new(l, r), &HashMap::new(), 100).listed;
    let paths: Vec<&str> = a.iter().map(|x| x.left_path.as_deref().unwrap()).collect();
    assert_eq!(paths, vec!["a", "b.c"]);
    assert_eq!((a[0].left, a[0].right), (Some(1), Some(3)));
}

#[test]
fn an_empty_list_in_a_shifted_item_keeps_its_partner() {
    let left = r#"{"orders":[{"id":1,"lines":[]},{"id":2,"lines":[]}]}"#;
    let right = r#"{"orders":[{"id":9,"lines":[{"a":1},{"a":2}]},{"id":1,"lines":[]},{"id":2,"lines":[]}]}"#;
    let session = crate::compare(left, right, &Options::default())
        .session
        .unwrap();
    let lists = session.arrays().listed;
    assert_eq!(lists.len(), 2);
    for list in lists {
        let table = session.table(&list.id()).unwrap();
        assert_eq!(table.rows.len(), list.right.unwrap());
    }
}

#[test]
fn long_texts_sort_like_short_ones() {
    let item = |text: &str| format!(r#"{{"t":"{text}"}}"#);
    let texts = ["bbb".into(), "z".repeat(200), "aaa".into(), "m".repeat(200)];
    let list = format!("[{}]", texts.map(|t: String| item(&t)).join(","));
    let table = table_for(&list, &list, &Options::default(), "");
    assert_eq!(sorted(&table, 0, false), [2, 0, 3, 1]);
}

#[test]
fn the_largest_arrays_are_listed_wherever_they_are() {
    let small = (0..20).map(|i| format!(r#""s{i}":[{{"x":1}}]"#));
    let text = format!(
        r#"{{{},"big":[{{"x":1}},{{"x":2}}]}}"#,
        small.collect::<Vec<_>>().join(",")
    );
    let found = arrays(&Sides::new(p(&text), p(&text)), &HashMap::new(), 5);
    assert_eq!((found.listed.len(), found.total), (5, 21));
    assert_eq!(found.listed[0].id().path, "big");
}

#[test]
fn an_array_hidden_by_a_repeated_name_is_not_listed() {
    let text = r#"{"a":[{"x":1}],"a":5}"#;
    let found = arrays(&Sides::new(p(text), p(text)), &HashMap::new(), 5);
    assert_eq!(found.total, 0);
}

#[test]
fn large_numbers_in_a_column_sort_by_value() {
    let list = r#"[{"n":9007199254740993},{"n":9007199254740992}]"#;
    let table = table_for(list, list, &Options::default(), "");
    assert_eq!(sorted(&table, 0, false), [1, 0]);
}
