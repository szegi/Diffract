use std::path::{Path, PathBuf};

use super::key::{key_bytes, key_label};
use super::*;
use crate::diff::{ChangeKind, Cmp, Options};
use crate::json::{parse, ParseOptions};
use crate::side::Sides;

/// A folder for one test, deleted when it is done.
struct TestDir(PathBuf);

impl TestDir {
    fn new(tag: &str) -> TestDir {
        let dir = std::env::temp_dir().join(format!("diffract-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TestDir(dir)
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    fn config(&self, left: &str, right: &str, key: &str, opts: Options) -> Config {
        let files = Sides::new(self.write("left", left), self.write("right", right));
        let mut cfg = Config::new(files, key, opts);
        cfg.work_dir = self.0.join("work");
        cfg
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A finished comparison, with its report checked and read.
struct Done {
    outcome: Outcome,
    report: String,
}

fn go(tag: &str, left: &str, right: &str, key: &str, opts: Options) -> Result<Done, Error> {
    let dir = TestDir::new(tag);
    let cfg = dir.config(left, right, key, opts);
    let result = run(&cfg, &Progress::default());
    if result.is_err() {
        assert!(!cfg.work_dir.exists());
    }
    let outcome = result?;
    let report = std::fs::read_to_string(outcome.report()).unwrap();
    for line in report.lines() {
        parse(line, ParseOptions::default()).unwrap_or_else(|e| panic!("{e}: {line}"));
    }
    Ok(Done { outcome, report })
}

fn plain(tag: &str, left: &str, right: &str, key: &str) -> Done {
    go(tag, left, right, key, Options::default()).unwrap()
}

fn counts(same: u64, changed: u64, removed: u64, added: u64) -> Counts {
    Counts {
        same,
        changed,
        added,
        removed,
    }
}

fn folder_names(dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(dir).unwrap().flatten();
    entries
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn ndjson_against_array_with_many_runs() {
    let n = 20_000;
    let mut left = String::new();
    let mut right = Vec::new();
    for i in 0..n {
        left.push_str(&format!(
            "{{\"id\":{i},\"name\":\"item {i}\",\"price\":{i},\"tags\":[\"x\"]}}\n"
        ));
        if i % 1000 == 7 {
            continue; // removed
        }
        let price = if i % 100 == 0 { i + 1 } else { i };
        // Different key order and spacing: still equal.
        right.push(format!(
            "  {{ \"price\": {price}, \"tags\": [\"x\"], \"name\": \"item {i}\", \"id\": {i} }}"
        ));
    }
    right.push(r#"  {"id": 99999, "name": "new", "price": 1, "tags": []}"#.into());
    let dir = TestDir::new("runs");
    let right = format!("[\n{}\n]\n", right.join(",\n"));
    let mut cfg = dir.config(&left, &right, "id", Options::default());
    cfg.batch = 1_500; // force many run files
    let out = run(&cfg, &Progress::default()).unwrap();
    assert_eq!(out.counts, counts(n - 20 - 200, 200, 20, 1));
    assert_eq!(out.files.left.format, Format::Ndjson);
    assert_eq!(out.files.right.format, Format::Array);
    let price = FieldCount {
        kind: ChangeKind::Modified,
        path: "price".into(),
        count: 200,
    };
    assert_eq!(out.fields, [price]);
    // Run files are gone, the report stays and holds every difference.
    assert_eq!(folder_names(&cfg.work_dir), ["report.ndjson"]);
    let report = std::fs::read_to_string(out.report()).unwrap();
    assert_eq!(report.lines().count(), 221);

    let is_changed = |s: &&Sample| s.status == RecordStatus::Changed;
    let sample = out.samples.iter().find(is_changed).unwrap();
    let records = out.records(sample, 2).unwrap();
    assert!(records.left.unwrap().contains("\"price\": 0"));
    assert!(records.right.unwrap().contains("\"price\": 1"));
    drop(out);
    assert!(!cfg.work_dir.exists());
}

#[test]
fn duplicates_missing_keys_invalid_lines_and_positions() {
    let left = "{\"k\":\"a\",\"v\":1}\n\n{\"k\":\"a\",\"v\":2}\n{\"v\":3}\n{bad json\n{\"k\":\"b\",\"v\":4}\n";
    let right = "{\"k\":\"b\",\"v\":4}\n{\"k\":\"a\",\"v\":1}\n";
    let out = plain("dups", left, right, "k").outcome;
    let file = &out.files.left;
    assert_eq!((file.duplicates, file.no_key, file.invalid), (1, 1, 1));
    let error = file.first_error.as_ref().unwrap();
    assert!(error.starts_with("Record 4:"), "{error}");
    // Removed: the second "a" and the record without a key.
    assert_eq!(out.counts, counts(2, 0, 2, 0));

    let by_position = plain("positions", left, right, "").outcome;
    assert_eq!(by_position.counts.changed, 2);
    assert_eq!(by_position.samples[0].key, "#1");
}

#[test]
fn options_apply_per_record() {
    let file = |date: &str, name: &str| -> String {
        (0..3000)
            .map(|i| format!("{{\"id\":{i},\"ts\":\"{date}\",\"name\":\"{name}\"}}\n"))
            .collect()
    };
    let opts = Options {
        ignore_paths: vec!["ts".into()],
        ignore_case: true,
        ..Options::default()
    };
    let (left, right) = (file("2026-01-01", "Item"), file("2026-02-02", "ITEM"));
    let out = go("opts", &left, &right, "id", opts).unwrap().outcome;
    assert_eq!(out.counts, counts(3000, 0, 0, 0));
}

#[test]
fn a_cancelled_comparison_leaves_nothing_behind() {
    let dir = TestDir::new("cancel");
    let cfg = dir.config("{\"id\":1}\n", "{\"id\":1}\n", "id", Options::default());
    let progress = Progress::default();
    progress.cancel();
    assert_eq!(run(&cfg, &progress).err(), Some(Error::Cancelled));
    assert!(!cfg.work_dir.exists());
}

#[test]
fn exact_keys() {
    let l = "{\"id\":9007199254740993,\"v\":1}\n{\"id\":9007199254740992,\"v\":2}\n{\"id\":1.50}\n{\"id\":{\"a\":1,\"b\":2}}\n";
    let r = "{\"id\":9007199254740992,\"v\":2}\n{\"id\":9007199254740993,\"v\":1}\n{\"id\":1.5}\n{\"id\":{\"b\":2,\"a\":1}}\n";
    assert_eq!(
        plain("exact", l, r, "id").outcome.counts,
        counts(4, 0, 0, 0)
    );
    let ignore_case = Options {
        ignore_case: true,
        ..Options::default()
    };
    let same = go(
        "case",
        r#"{"id":"AB"}"#,
        r#"{"id":"ab"}"#,
        "id",
        ignore_case,
    )
    .unwrap();
    assert_eq!(same.outcome.counts, counts(1, 0, 0, 0));
    // Records without the key are never paired.
    let unpaired = plain("nokey", r#"{"v":1}"#, r#"{"v":1}"#, "id");
    assert_eq!(unpaired.outcome.counts, counts(0, 0, 1, 1));
}

#[test]
fn large_files_differ_where_documents_do() {
    let keyed = Options {
        array_match_key: Some("id".into()),
        ..Options::default()
    };
    let compared_order = Options {
        ignore_key_order: false,
        null_equals_missing: true,
        ..Options::default()
    };
    let ignoring = Options {
        ignore_paths: vec!["x".into()],
        ..keyed.clone()
    };
    for (left, right, opts) in [
        (
            r#"{"id":1,"s":[{"o":1},{"o":2}]}"#,
            r#"{"id":1,"s":[{"o":2},{"o":1}]}"#,
            &keyed,
        ),
        (r#"{"id":1,"s":[1,2]}"#, r#"{"id":1,"s":[2,1]}"#, &ignoring),
        (
            r#"{"id":7,"a":null}"#,
            r#"{"a":null,"id":7}"#,
            &compared_order,
        ),
        (
            r#"{"id":1,"s":[{"id":1},{"id":2}]}"#,
            r#"{"id":1,"s":[{"id":2},{"id":1}]}"#,
            &keyed,
        ),
    ] {
        let session = crate::compare(left, right, opts).session.unwrap();
        let is_changed = u64::from(session.counts.total() > 0);
        let large = go("same-rules", left, right, "id", opts.clone()).unwrap();
        assert_eq!(
            large.outcome.counts,
            counts(1 - is_changed, is_changed, 0, 0),
            "{left}"
        );
    }
}

#[test]
fn array_records_and_broken_arrays() {
    let rows = plain(
        "rows",
        "[1,\"a\"]\n[2,\"b\"]\n",
        "[1,\"a\"]\n[2,\"c\"]\n",
        "0",
    );
    assert_eq!(rows.outcome.counts, counts(1, 1, 0, 0));
    let whole = r#"[{"id":1},{"id":2}]"#;
    for (bad, note, same) in [
        (r#"[{"id":1},{"id":2}"#, "never closed", 2),
        (r#"[{"id":1},{"id":2},"#, "never closed", 2),
        (r#"[{"id":1},{"id""#, "never closed", 1),
        (r#"[{"id":1},{"id":2}] [3]"#, "after the end", 2),
        (r#"[{"id":1},,{"id":2}]"#, "empty element", 2),
        (r#"[{"id":1},{"id":2},]"#, "comma after the last", 2),
        (
            r#"[{"id":1}},{"id":2}]"#,
            "brace too many after record 1",
            2,
        ),
        (
            r#"[}{"id":1},{"id":2}]"#,
            "brace too many before record 1",
            2,
        ),
        (r#"[}"#, "brace too many", 0),
        (
            r#"[{"id":1},"id":5},{"id":2}]"#,
            "brace too many after record 2",
            2,
        ),
        (r#"[{"id":1},{"id":2}"#, "after record 2", 2),
        (r#"[{"id":1},{"id":2"#, "after record 1", 1),
    ] {
        let out = plain("broken", whole, bad, "id").outcome;
        let problem = out.files.right.problem.as_ref().unwrap();
        assert!(problem.contains(note), "{bad}: {problem}");
        assert_eq!(out.counts.same, same, "{bad}");
    }
    let spaced = "[ {\"id\":1} , {\"id\":2} ]\n";
    let fine = plain("fine", whole, spaced, "id").outcome;
    assert_eq!(fine.files.right.problem, None);
    let empty = plain("empty", "[]", "", "id").outcome;
    assert_eq!(empty.counts, Counts::default());
    let document = "{\n  \"id\": 1\n}\n";
    let error = go("doc", document, whole, "id", Options::default())
        .err()
        .unwrap();
    assert!(
        error.to_string().contains("single JSON document"),
        "{error}"
    );
}

#[test]
fn the_report_is_complete() {
    let fields: Vec<String> = (0..80).map(|i| format!("\"f{i}\":0")).collect();
    let l = format!(
        "{{\"id\":1,\"t\":\"{}\",{}}}\n",
        "x".repeat(1000),
        fields.join(",")
    );
    let r = l.replace(":0", ":1").replace("xx\"", "xy\"");
    let full = plain("full", &l, &r, "id");
    assert_eq!(full.report.matches("\"kind\"").count(), 81);
    assert!(full.report.contains(&l[12..900]));
    assert_eq!(full.outcome.samples[0].change_count, 81);
    // Key order as a difference stays valid JSON.
    let opts = Options {
        ignore_key_order: false,
        ..Options::default()
    };
    let order = go(
        "order",
        r#"{"id":1,"a":1}"#,
        r#"{"a":1,"id":1}"#,
        "id",
        opts,
    )
    .unwrap();
    assert!(order.report.contains(r#""old":["id", "a"]"#));
}

#[test]
fn duplicates_on_one_side_are_counted() {
    let three = "{\"id\":1}\n{\"id\":1}\n{\"id\":1}\n";
    let out = plain("dup1", three, "{\"id\":2}\n", "id").outcome;
    assert_eq!(out.files.left.duplicates, 2);
}

#[test]
fn many_runs_merge_in_passes() {
    let text: String = (0..3000)
        .map(|i| format!("{{\"id\":{},\"v\":1}}\n", (i * 7919) % 3000))
        .collect();
    let dir = TestDir::new("passes");
    let mut cfg = dir.config(&text, &text, "id", Options::default());
    cfg.batch = 10; // 300 runs
    let out = run(&cfg, &Progress::default()).unwrap();
    assert_eq!(out.counts, counts(3000, 0, 0, 0));
}

#[test]
fn a_rare_status_is_always_listed() {
    let line = |i: u32, v: u32| format!("{{\"id\":{i},\"v\":{v}}}\n");
    let left: String = (0..100).map(|i| line(i, 0)).collect();
    let right: String = (1..101).map(|i| line(i, 1)).collect();
    let dir = TestDir::new("fair");
    let mut cfg = dir.config(&left, &right, "id", Options::default());
    cfg.max_samples = 10;
    let out = run(&cfg, &Progress::default()).unwrap();
    let listed = |status| out.samples.iter().filter(|s| s.status == status).count();
    let shares = RecordStatus::ALL.map(listed);
    assert_eq!(shares, [8, 1, 1]);
}

#[test]
fn a_job_reports_back_and_cleans_up() {
    let dir = TestDir::new("job");
    let mut cfg = dir.config(
        "{\"id\":1,\"v\":1}\n{\"id\":2,\"v\":2}\n",
        "{\"id\":2,\"v\":3}\n{\"id\":1,\"v\":1}\n",
        "id",
        Options::default(),
    );
    let left = cfg.files.left.clone();
    let (send, done) = std::sync::mpsc::channel();
    let job = Job::start(cfg, move || send.send(()).unwrap()).unwrap();
    done.recv().unwrap();
    let out = job.poll().unwrap().unwrap();
    assert!(job.poll().is_none());
    assert_eq!(out.counts, counts(1, 1, 0, 0));
    assert_eq!(job.progress().files.left.records(), 2);
    let report = out.report();
    assert!(report.exists());
    drop(out);
    assert!(!report.exists());

    assert_eq!(file_info(&left).unwrap().size, 30);
    assert!(file_info(&dir.0).unwrap_err().contains("is a folder"));
    let missing = Sides::new(dir.0.join("nope"), left);
    cfg = Config::new(missing, "id", Options::default());
    let error = Job::start(cfg, || {}).err().unwrap();
    assert!(error.starts_with("File not found"), "{error}");
}

#[test]
fn keys_sort_and_print_back() {
    let n = |s: &str| parse(s, ParseOptions::default()).unwrap();
    let o = Options::default();
    let cmp = Cmp::new(&o).0;
    let k = |s: &str| {
        let mut v = Vec::new();
        key_bytes(&n(s), &cmp, &mut v);
        v
    };
    let sorted = [
        "-1e30",
        "-20",
        "-5",
        "-1.5",
        "-0.01",
        "0",
        "0.001",
        "0.5",
        "1",
        "1.5",
        "3",
        "20",
        "9007199254740992",
        "9007199254740993",
        "1e400",
    ];
    for w in sorted.windows(2) {
        assert!(k(w[0]) < k(w[1]), "{} < {}", w[0], w[1]);
    }
    assert_eq!(k("1e2"), k("100.0"));
    assert_ne!(k("\"1\""), k("1"));
    let label = |s: &str| key_label(&n(&format!("{{\"k\":{}}}", s)), "k", 1);
    for t in ["-5", "0", "1.5", "0.001", "-9007199254740993", "[1,2]"] {
        assert_eq!(label(t), t);
    }
    assert_eq!(
        (
            label("\"abc\"").as_str(),
            label("1e3").as_str(),
            label("1e99").as_str()
        ),
        ("abc", "1000", "1e99")
    );
}
