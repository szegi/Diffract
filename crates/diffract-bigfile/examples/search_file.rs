//! Opens a file, reads all of it once, and searches it.
//! cargo run --release -p diffract-bigfile --example search_file -- <file> <text>
use std::sync::mpsc;
use std::time::Instant;

use diffract_bigfile::{BigFile, Query, Search};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(path), Some(text)) = (args.next(), args.next()) else {
        return Err("give a file and a text to find".into());
    };
    let path = std::path::Path::new(&path);

    let start = Instant::now();
    let (send, done) = mpsc::channel::<()>();
    let file = BigFile::open(path, move || drop(send))?;
    let first = file.rows(0..50)?.len();
    println!("{first} rows after {:?}", start.elapsed());
    let _ = done.recv();
    let extent = file.extent();
    println!("{} lines after {:?}", extent.lines, start.elapsed());

    for (is_regex, match_case) in [(false, true), (false, false), (true, false)] {
        let start = Instant::now();
        let (send, done) = mpsc::channel::<()>();
        let query = Query::new(&text, is_regex, match_case)?;
        let search = Search::start(path, query, move || drop(send))?;
        let _ = done.recv();
        let how = format!("regex {is_regex}, match case {match_case}");
        println!("{} hits in {:?} ({how})", search.total(), start.elapsed());
    }

    let start = Instant::now();
    let row = file.row_of_line(extent.lines / 2)?;
    let count = file.rows(row..row + 50)?.len();
    println!("{count} rows from the middle in {:?}", start.elapsed());
    Ok(())
}
