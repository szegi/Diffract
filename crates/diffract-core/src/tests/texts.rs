use super::*;

#[test]
fn documents_that_cannot_be_compared() {
    let outcome = compare("{", " \n", &opts());
    assert!(outcome.session.is_none());
    assert_eq!(outcome.documents.right, Document::Empty);
    let error = outcome.documents.left.error().unwrap();
    assert_eq!((error.line, error.column, error.offset), (1, 2, 1));
}

#[test]
fn format_and_minify() {
    let mut o = opts();
    o.sort_keys = true;
    assert_eq!(
        transform(r#"{"b":1,"a":[1,{}]}"#, Transform::Format, &o).unwrap(),
        "{\n  \"a\": [\n    1,\n    {}\n  ],\n  \"b\": 1\n}"
    );
    assert_eq!(transform("[]", Transform::Format, &o).unwrap(), "[]");
    assert_eq!(
        transform("{ \"a\" : [ 1 , 2 ] }", Transform::Minify, &o).unwrap(),
        r#"{"a":[1,2]}"#
    );
    assert!(transform("{", Transform::Format, &o).is_err());
}

#[test]
fn files_that_are_not_text_are_refused() {
    assert_eq!(decode_text(b"\xEF\xBB\xBF{}".to_vec()).unwrap(), "{}");
    assert_eq!(decode_text(b"\xFF\xFE{\0}\0".to_vec()).unwrap(), "{}");
    assert!(decode_text(b"{\n\"a\":\"\xE9\"}".to_vec())
        .unwrap_err()
        .contains("line 2"));
}
