use super::*;

fn modified_count(a: &str, b: &str, o: &Options) -> usize {
    let session = session(a, b, o);
    session.counts.get(ChangeKind::Modified)
}

#[test]
fn large_documents_are_fast() {
    let mut a = String::from("[");
    let mut b = String::from("[");
    for i in 0..60000 {
        if i > 0 {
            a.push(',');
            b.push(',');
        }
        a.push_str(&format!(
            r#"{{"id":{},"name":"item {}","tags":["x","y"],"price":{}.5}}"#,
            i, i, i
        ));
        let price = if i % 997 == 0 { i + 1 } else { i };
        b.push_str(&format!(
            r#"{{"id":{},"name":"item {}","tags":["x","y"],"price":{}.5}}"#,
            i, i, price
        ));
    }
    a.push(']');
    b.push(']');
    let t = std::time::Instant::now();
    let modified = modified_count(&a, &b, &opts());
    let el = t.elapsed();
    assert_eq!(modified, 61);
    eprintln!("60k items ({} MB): {:?}", a.len() / 1_000_000, el);

    let mut o = opts();
    o.ignore_array_order = true;
    let t = std::time::Instant::now();
    let modified = modified_count(&a, &b, &o);
    eprintln!("unordered: {:?}", t.elapsed());
    assert_eq!(modified, 61, "similar items pair up");

    o.array_match_key = Some("id".into());
    let modified = modified_count(&a, &b, &o);
    assert_eq!(modified, 61);
}

#[test]
fn deep_nesting_is_bounded() {
    let deep = "[".repeat(5000) + &"]".repeat(5000);
    let e = with_big_stack(|| parse(&deep, false).map(|_| ()))
        .unwrap()
        .unwrap_err();
    assert!(e.message.contains("too deep"));
    let ok = "[".repeat(3000) + &"]".repeat(3000);
    let differences = with_big_stack(move || session(&ok, &ok, &opts()).counts.total()).unwrap();
    assert_eq!(differences, 0);
}

#[test]
fn large_dissimilar_documents_stay_fast() {
    let t = std::time::Instant::now();
    let objs = |s: &str, k: usize| {
        format!(
            "[{}]",
            (0..20_000)
                .map(|i| format!(r#"{{"id":{},"a":"{}{}"}}"#, i + k, s, i))
                .collect::<Vec<_>>()
                .join(",")
        )
    };
    assert_eq!(
        run(&objs("l", 0), &objs("r", 50_000), &opts())
            .changes
            .len(),
        40_000
    );
    let keys = |p: &str| {
        format!(
            "{{{}}}",
            (0..50_000)
                .map(|i| format!(r#""{}{}":{}"#, p, i, i))
                .collect::<Vec<_>>()
                .join(",")
        )
    };
    run(&keys("key"), &keys("kex"), &opts());
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
}
