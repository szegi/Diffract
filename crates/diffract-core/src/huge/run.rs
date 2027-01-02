//! One comparison from start to finish.

use std::io;
use std::thread::ScopedJoinHandle;
use std::time::Instant;

use super::index::{index_file, IndexedFile};
use super::join::{Feed, Join};
use super::work_dir::WorkDir;
use super::{Config, Error, Outcome, Progress};
use crate::diff::Cmp;
use crate::side::{Side, Sides};

const STACK: usize = 128 << 20;

pub fn run(cfg: &Config, progress: &Progress) -> Result<Outcome, Error> {
    let started = Instant::now();
    let work = WorkDir::create(&cfg.work_dir)
        .map_err(|e| Error::Failed(format!("{}: {e}", cfg.work_dir.display())))?;
    let (mut cmp, mut pattern_errors) = Cmp::new(&cfg.opts);
    pattern_errors.extend(crate::sort::rule_errors(&cfg.opts.sort_rules));
    cmp.preview = usize::MAX; // the report holds complete values

    let Sides { left, right } = index_both(cfg, &cmp, &work, progress)?;
    let mut files = Sides::new(left.summary, right.summary);
    let mut feeds = Sides::new(Feed::new(left.runs)?, Feed::new(right.runs)?);

    progress.start_comparing();
    let mut join = Join::new(cfg, &cmp, &work.report())?;
    join.all(&mut feeds, progress)?;
    let found = join.finish()?;
    files.left.duplicates = feeds.left.duplicates;
    files.right.duplicates = feeds.right.duplicates;
    drop(feeds); // Windows cannot delete files that are still open
    work.remove_run_files();

    Ok(Outcome {
        files,
        key: cfg.key.clone(),
        counts: found.counts,
        fields: found.fields,
        samples: found.samples,
        pattern_errors,
        elapsed: started.elapsed(),
        work,
    })
}

/// Index both files at the same time.
fn index_both(
    cfg: &Config,
    cmp: &Cmp,
    work: &WorkDir,
    progress: &Progress,
) -> Result<Sides<IndexedFile>, Error> {
    std::thread::scope(|scope| {
        let start = |side| {
            std::thread::Builder::new()
                .stack_size(STACK)
                .spawn_scoped(scope, move || index_file(side, cfg, cmp, work, progress))
        };
        let (left, right) = (start(Side::Left), start(Side::Right));
        Ok(Sides::new(wait(left)?, wait(right)?))
    })
}

type IndexThread<'s> = ScopedJoinHandle<'s, Result<IndexedFile, Error>>;

fn wait(thread: io::Result<IndexThread>) -> Result<IndexedFile, Error> {
    let thread = thread.map_err(|e| Error::Failed(format!("could not start worker: {e}")))?;
    thread
        .join()
        .unwrap_or_else(|_| Err(Error::Failed("indexing failed unexpectedly".into())))
}
