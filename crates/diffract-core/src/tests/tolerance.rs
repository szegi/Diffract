use super::*;

fn tolerant(tolerance: f64) -> Options {
    Options {
        number_tolerance: tolerance,
        ..opts()
    }
}

fn found(a: &str, b: &str, tolerance: f64) -> Vec<(String, &'static str)> {
    kinds(&run(a, b, &tolerant(tolerance)))
}

#[test]
fn an_inserted_number_does_not_shift_the_others() {
    let add = |path: &str| vec![(path.to_string(), "add")];
    assert_eq!(
        found("[1.5,3,4.5,6]", "[0.7,1.5,3.001,4.5,6]", 0.01),
        add("[0]")
    );
    assert_eq!(found("[1,2,3,4]", "[1,2,9,3,4]", 0.01), add("[2]"));
}

#[test]
fn numbers_that_are_close_line_up() {
    assert_eq!(found("[1.0,1.1]", "[1.1,1.0]", 0.2), []);
    assert_eq!(
        found(r#"[{"x":1,"y":2}]"#, r#"[{"x":1.001,"y":2.001}]"#, 0.01),
        []
    );
    let objects = |shift: f64| {
        let item = |n: i32| format!(r#"{{"x":{},"y":{}}}"#, f64::from(n) + shift, n * 7);
        (0..9).map(item).collect::<Vec<_>>().join(",")
    };
    let (left, right) = (format!("[{}]", objects(0.0)), objects(0.001));
    let right = format!(r#"[{{"x":50,"y":1}},{right}]"#);
    assert_eq!(found(&left, &right, 0.01), [("[0]".to_string(), "add")]);
}

#[test]
fn numbers_that_moved_are_found() {
    assert_eq!(
        found("[1,2,3]", "[3,1,2]", 0.01),
        [("[2]".to_string(), "mov")]
    );
}

#[test]
fn long_arrays_line_up() {
    let list = |shift: f64, first: &str| {
        let numbers: Vec<String> = (0..5000)
            .map(|n| (f64::from(n) + shift).to_string())
            .collect();
        format!("[{first}{}]", numbers.join(","))
    };
    let c = run(&list(0.0, ""), &list(0.0, "-7,"), &tolerant(0.01));
    assert_eq!(kinds(&c), [("[0]".to_string(), "add")]);
}

fn without_order(a: &str, b: &str, tolerance: f64) -> Vec<(String, &'static str)> {
    let options = Options {
        ignore_array_order: true,
        ..tolerant(tolerance)
    };
    kinds(&run(a, b, &options))
}

#[test]
fn without_order_the_most_items_pair() {
    assert_eq!(without_order("[1.0,1.2]", "[1.1,0.9]", 0.1), []);
    assert_eq!(without_order("[1.0,1.1]", "[1.1,1.2]", 0.1), []);
    let points = |list: &[f64]| {
        let point = |x: &f64| format!(r#"{{"x":{x},"y":[1,{x}]}}"#);
        format!("[{}]", list.iter().map(point).collect::<Vec<_>>().join(","))
    };
    let (a, b) = (points(&[1.0, 1.2]), points(&[1.1, 0.9]));
    assert_eq!(without_order(&a, &b, 0.1), []);
    assert_eq!(without_order(&format!("[{a}]"), &format!("[{b}]"), 0.1), []);
    let (a, b) = (points(&[1.0, 1.1, 5.0]), points(&[7.0, 1.2, 1.1]));
    assert_eq!(without_order(&a, &b, 0.1).len(), 2);
}

#[test]
fn long_arrays_pair_without_order() {
    let list = |numbers: &mut dyn Iterator<Item = u32>, shift: f64, object: bool| {
        let item = |n: u32| match (f64::from(n) + shift, object) {
            (n, true) => format!(r#"{{"x":{n},"y":1}}"#),
            (n, false) => n.to_string(),
        };
        format!("[{}]", numbers.map(item).collect::<Vec<_>>().join(","))
    };
    for object in [false, true] {
        for shift in [0.0, 0.0005] {
            let a = list(&mut (0..3000), 0.0, object);
            let b = list(&mut (0..3000).rev(), shift, object);
            assert_eq!(without_order(&a, &b, 0.001), [], "{object} {shift}");
        }
    }
}

#[test]
fn many_numbers_that_moved_are_found() {
    let list = |from: u32| {
        let numbers = (0..400).map(|n| ((n + from) % 400).to_string());
        format!("[{}]", numbers.collect::<Vec<_>>().join(","))
    };
    let found = found(&list(0), &list(150), 0.01);
    assert!(found.iter().all(|(_, kind)| *kind == "mov"), "{found:?}");
    assert_eq!(found.len(), 150);
}

#[test]
fn whole_numbers_are_compared_exactly() {
    let changed = |a, b, tolerance| !found(a, b, tolerance).is_empty();
    assert!(changed("9007199254740990", "9007199254740992", 0.5));
    assert!(changed("9007199254740993", "9007199254740992", 0.5));
    assert!(!changed("9007199254740993", "9007199254740992", 1.0));
    assert!(!changed("1.0", "1.01", 0.01));
    assert!(changed("-1e400", "1", 0.5));
}
