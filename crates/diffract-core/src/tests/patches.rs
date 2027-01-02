//! A tiny JSON Patch applier proves the generated patches right.

use super::*;

fn unescape(tok: &str) -> String {
    tok.replace("~1", "/").replace("~0", "~")
}

fn apply_op(root: &mut Node, op: &str, path: &str, value: Option<Node>) {
    let toks: Vec<String> = path.split('/').skip(1).map(unescape).collect();
    let (last, parents) = toks.split_last().expect("root ops not used");
    let mut cur = root;
    for t in parents {
        cur = match &mut cur.value {
            Value::Object(m) => {
                let i = m.iter().rposition(|x| &x.key == t).unwrap();
                &mut m[i].node
            }
            Value::Array(a) => &mut a[t.parse::<usize>().unwrap()],
            _ => panic!("bad path {}", path),
        };
    }
    match (&mut cur.value, op) {
        (Value::Object(m), "remove") => {
            let i = m.iter().rposition(|x| &x.key == last).unwrap();
            m.remove(i);
        }
        (Value::Object(m), "add" | "replace") => {
            let v = value.unwrap();
            match m.iter().rposition(|x| &x.key == last) {
                Some(i) => m[i].node = v,
                None => m.push(Member {
                    key: last.clone(),
                    key_span: Span::default(),
                    node: v,
                }),
            }
        }
        (Value::Array(a), "remove") => {
            a.remove(last.parse::<usize>().unwrap());
        }
        (Value::Array(a), "add") => {
            let v = value.unwrap();
            if last == "-" {
                a.push(v)
            } else {
                a.insert(last.parse::<usize>().unwrap(), v)
            }
        }
        (Value::Array(a), "replace") => {
            a[last.parse::<usize>().unwrap()] = value.unwrap();
        }
        _ => panic!("cannot apply {} at {}", op, path),
    }
}

fn get_at<'a>(root: &'a Node, path: &str) -> &'a Node {
    let mut cur = root;
    for t in path.split('/').skip(1).map(unescape) {
        cur = match &cur.value {
            Value::Object(m) => &m[m.iter().rposition(|x| x.key == t).unwrap()].node,
            Value::Array(a) => &a[t.parse::<usize>().unwrap()],
            _ => panic!(),
        };
    }
    cur
}

pub(super) fn assert_patch_roundtrip(a: &str, b: &str, o: &Options) {
    let mut l = parse(a, true).unwrap();
    let r = parse(b, true).unwrap();
    let c = compare_nodes(&l, &r, o);
    for p in c.patch.iter() {
        if p.op == "move" {
            let from = p.from.as_ref().unwrap();
            let v = get_at(&l, from).clone();
            apply_op(&mut l, "remove", from, None);
            apply_op(&mut l, "add", &p.path, Some(v));
            continue;
        }
        let v = p.value.as_ref().map(|s| parse(s, false).unwrap());
        apply_op(&mut l, p.op, &p.path, v);
    }
    let again = compare_nodes(&l, &r, o);
    assert!(
        again.changes.is_empty(),
        "patch did not reproduce the right side: {:?}\npatch: {}",
        kinds(&again),
        patch_to_string(&c.patch)
    );
}

#[test]
fn patch_roundtrips() {
    let o = opts();
    let cases = [
        (
            r#"{"a":1,"b":{"c":[1,2,3],"d":"x"}}"#,
            r#"{"a":2,"b":{"c":[0,1,3,4],"e":"y"}}"#,
        ),
        (r#"[{"x":1},{"x":2},{"x":3}]"#, r#"[{"x":2},{"x":3,"y":1}]"#),
        (r#"{"a/b":{"~k":1}}"#, r#"{"a/b":{"~k":2}}"#),
        ("[1,2,3]", "[]"),
        ("[]", "[1,[2,3]]"),
    ];
    for (a, b) in cases {
        assert_patch_roundtrip(a, b, &o);
    }
}

#[test]
fn patch_applies_to_the_real_original_under_sort_rules() {
    let mut o = opts();
    o.sort_rules = vec![sort_items("", Some("id"))];
    let (a, b) = (
        r#"[{"id":3,"v":1},{"id":1,"v":1},{"id":2,"v":1}]"#,
        r#"[{"id":1,"v":1},{"id":2,"v":9},{"id":3,"v":1}]"#,
    );
    let patch = parse(&session(a, b, &o).patch(), false).unwrap();
    let mut doc = parse(a, false).unwrap();
    let Value::Array(ops) = patch.value else {
        panic!()
    };
    for op in ops {
        let Value::Object(m) = op.value else { panic!() };
        let s = |k: &str| {
            m.iter().find(|x| x.key == k).map(|x| match &x.node.value {
                Value::String(s) => s.clone(),
                _ => panic!(),
            })
        };
        let value = m.iter().find(|x| x.key == "value").map(|x| x.node.clone());
        match s("op").unwrap().as_str() {
            "move" => {
                let v = get_at(&doc, &s("from").unwrap()).clone();
                apply_op(&mut doc, "remove", &s("from").unwrap(), None);
                apply_op(&mut doc, "add", &s("path").unwrap(), Some(v));
            }
            op => apply_op(&mut doc, op, &s("path").unwrap(), value),
        }
    }
    assert_eq!(
        crate::json::raw_json(&doc),
        crate::json::raw_json(&parse(b, false).unwrap())
    );
}
