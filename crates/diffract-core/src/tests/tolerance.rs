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

#[test]
fn whole_numbers_are_compared_exactly() {
    let changed = |a, b, tolerance| !found(a, b, tolerance).is_empty();
    assert!(changed("9007199254740990", "9007199254740992", 0.5));
    assert!(changed("9007199254740993", "9007199254740992", 0.5));
    assert!(!changed("9007199254740993", "9007199254740992", 1.0));
    assert!(!changed("1.0", "1.01", 0.01));
    assert!(changed("-1e400", "1", 0.5));
}
