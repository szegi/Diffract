use super::*;

fn p(s: &str) -> Result<Node, ParseError> {
    parse(s, ParseOptions::default())
}

#[test]
fn parses_basic_document() {
    let n = p(r#"{"a": [1, 2.5, -3e2], "b": {"c": null, "d": true}, "e": "x\nyé"}"#).unwrap();
    assert_eq!(
        compact(&n, 1000),
        r#"{"a":[1,2.5,-3e2],"b":{"c":null,"d":true},"e":"x\nyé"}"#
    );
}

#[test]
fn reports_error_positions() {
    let e = p("{\n  \"a\": 1,\n  \"b\" 2\n}").unwrap_err();
    assert_eq!((e.line, e.column), (3, 7));
    assert!(e.message.contains("expected ':'"), "{}", e.message);
    let e = p("[1, 2").unwrap_err();
    assert!(e.message.contains("end of input"));
    let e = p("").unwrap_err();
    assert_eq!(e.message, "Document is empty");
    let e = p("[1,]").unwrap_err();
    assert!(e.message.contains("Trailing comma"));
    assert!(p("01").is_err());
    assert!(p("{} x").is_err());
}

#[test]
fn lenient_mode_accepts_comments_and_trailing_commas() {
    let src = "// header\n{ /* c */ \"a\": [1, 2,], }";
    assert!(p(src).is_err());
    let n = parse(src, ParseOptions { lenient: true }).unwrap();
    assert_eq!(compact(&n, 100), r#"{"a":[1,2]}"#);
}

#[test]
fn spans_are_byte_ranges() {
    let src = "{\"é😀\": \"v\"}";
    let n = p(src).unwrap();
    let Value::Object(m) = &n.value else { panic!() };
    let text = |s: Span| &src[s.start as usize..s.end as usize];
    assert_eq!(text(m[0].key_span), "\"é😀\"");
    assert_eq!(text(m[0].node.span), "\"v\"");
    assert_eq!(text(n.span), src);
}

#[test]
fn numbers_compare_exactly() {
    let n = |s: &str| match p(s).unwrap().value {
        Value::Number(x) => x,
        _ => panic!(),
    };
    for (a, b) in [
        ("1", "1.0"),
        ("100", "1e2"),
        ("0", "-0.0"),
        ("1.50", "15e-1"),
        ("1000000000000000000", "1e18"),
        ("1e400", "10e399"),
    ] {
        assert!(n(a).same(&n(b)), "{} = {}", a, b);
    }
    for (a, b) in [
        ("9007199254740993", "9007199254740992"),
        ("1234567890123456789", "1234567890123456788"),
        ("18446744073709551616", "18446744073709551617"),
        ("1e400", "1e500"),
        ("0.1", "0.10000000000000000001"),
        ("1e-400", "0"),
        ("1", "-1"),
    ] {
        assert!(!n(a).same(&n(b)), "{} != {}", a, b);
    }
}

#[test]
fn lone_surrogates_survive() {
    let out = |s: &str| compact(&p(s).unwrap(), 100);
    assert_eq!(out(r#""\ud800""#), r#""\ud800""#);
    assert_eq!(out(r#""x\udbffy""#), r#""x\udbffy""#);
    assert_ne!(out(r#""\ud800""#), out(r#""\udbff""#));
}

#[test]
fn surrogate_pairs_decode() {
    let n = p(r#""😀""#).unwrap();
    match n.value {
        Value::String(s) => assert_eq!(s, "😀"),
        _ => panic!(),
    }
}

#[test]
fn compact_truncates() {
    let n = p(r#"{"long": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#).unwrap();
    let s = compact(&n, 10);
    assert!(s.ends_with('…'));
    assert!(s.len() <= 14);
}
