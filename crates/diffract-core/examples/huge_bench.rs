// Generates two large record files and compares them in large-file mode.
// cargo run --release --example huge_bench -- <records> <dir>
use std::io::Write;

use diffract_core::{huge, Options, Sides};

fn main() {
    let mut args = std::env::args().skip(1);
    let n: u64 = args
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1_000_000);
    let dir = std::path::PathBuf::from(args.next().unwrap_or_else(|| "/tmp/huge".into()));
    std::fs::create_dir_all(&dir).unwrap();
    let lp = dir.join("left.ndjson");
    let rp = dir.join("right.json");
    if !lp.exists() {
        let mut l = std::io::BufWriter::new(std::fs::File::create(&lp).unwrap());
        let mut r = std::io::BufWriter::new(std::fs::File::create(&rp).unwrap());
        r.write_all(b"[\n").unwrap();
        let mut first = true;
        for i in 0..n {
            // Shuffle the order on the right: keys arrive in a different order.
            let id = (i * 2_654_435_761) % n;
            writeln!(l, "{{\"id\":{},\"sku\":\"SKU-{:08}\",\"name\":\"Product number {}\",\"price\":{}.99,\"stock\":{},\"tags\":[\"a\",\"b\"],\"updatedAt\":\"2026-11-01T10:00:00Z\"}}", i, i, i, i % 500, i % 37).unwrap();
            if id % 50_000 == 3 {
                continue;
            }
            let price = if id % 1000 == 0 {
                id % 500 + 1
            } else {
                id % 500
            };
            if !first {
                r.write_all(b",\n").unwrap();
            }
            first = false;
            write!(r, "{{\"updatedAt\":\"2026-12-01T10:00:00Z\",\"id\":{},\"sku\":\"SKU-{:08}\",\"name\":\"Product number {}\",\"price\":{}.99,\"stock\":{},\"tags\":[\"a\",\"b\"]}}", id, id, id, price, id % 37).unwrap();
        }
        r.write_all(b"\n]\n").unwrap();
    }
    let size = |p: &std::path::Path| std::fs::metadata(p).unwrap().len() / 1_000_000;
    eprintln!("left {} MB, right {} MB", size(&lp), size(&rp));
    let opts = Options {
        ignore_paths: vec!["updatedAt".into()],
        ..Options::default()
    };
    let cfg = huge::Config::new(Sides::new(lp, rp), "id", opts);
    let out = huge::run(&cfg, &huge::Progress::default()).unwrap();
    eprintln!("compared in {:.1}s", out.elapsed.as_secs_f64());
    eprintln!("{:?}", out.counts);
    eprintln!("report: {} MB", size(&out.report()));
}
