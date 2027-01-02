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

#[test]
#[ignore = "measures time"]
fn tolerance_timing() {
    let list = |shift: f64, first: &str, last: &str, count: u32| {
        let numbers = (0..count).map(|n| (f64::from(n) * 1.5 + shift).to_string());
        format!("[{first}{}{last}]", numbers.collect::<Vec<_>>().join(","))
    };
    let o = Options {
        number_tolerance: 0.01,
        ..opts()
    };
    for count in [2_000, 100_000] {
        let (a, b) = (
            list(0.0, "", "", count),
            list(0.001, "-9,", ",-8,-7", count),
        );
        let t = std::time::Instant::now();
        let c = run(&a, &b, &o);
        eprintln!(
            "{count} numbers: {:?}, {} changes",
            t.elapsed(),
            c.changes.len()
        );
    }
    // Nothing in common: the slowest case.
    let (a, b) = (list(0.0, "", "", 20_000), list(1e6, "", "", 20_000));
    let t = std::time::Instant::now();
    let c = run(&a, &b, &o);
    eprintln!(
        "different numbers: {:?}, {} changes",
        t.elapsed(),
        c.changes.len()
    );
}

/// Prints how long sequences take that have no unique items to go by.
#[test]
#[ignore = "measures time"]
fn repetitive_timing() {
    let mut seed = 7u64;
    let mut random = |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) % n
    };
    for (what, values, shift) in [
        ("unrelated", 5, 0),
        ("disjoint", 5, 5),
        ("rare", 100_000, 0),
    ] {
        let a: Vec<u64> = (0..1_000_000).map(|_| random(values)).collect();
        let b: Vec<u64> = (0..1_000_000).map(|_| random(values) + shift).collect();
        let start = std::time::Instant::now();
        let ops = crate::seqdiff::diff(&a, &b);
        eprintln!("{what}: {:?}, {} operations", start.elapsed(), ops.len());
    }
}
