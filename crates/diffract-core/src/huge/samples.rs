//! The records listed on screen: a fair selection of all that differ.

use super::outcome::{RecordStatus, Sample};

/// Keeps the first `limit` records of each status while the comparison runs.
pub(super) struct Samples {
    limit: usize,
    kept: Vec<Sample>,
    /// Records of each status kept so far.
    counts: [usize; RecordStatus::ALL.len()],
}

impl Samples {
    pub(super) fn new(limit: usize) -> Samples {
        Samples {
            limit,
            kept: Vec::new(),
            counts: [0; 3],
        }
    }

    pub(super) fn has_room(&self, status: RecordStatus) -> bool {
        self.counts[status as usize] < self.limit
    }

    pub(super) fn add(&mut self, sample: Sample) {
        self.counts[sample.status as usize] += 1;
        self.kept.push(sample);
    }

    /// At most `limit` records in all, shared fairly between the statuses so
    /// that a rare one is always represented.
    pub(super) fn finish(mut self) -> Vec<Sample> {
        let mut quota = self.fair_shares();
        self.kept.retain(|sample| {
            let left = &mut quota[sample.status as usize];
            let keep = *left > 0;
            *left = left.saturating_sub(1);
            keep
        });
        self.kept
    }

    fn fair_shares(&self) -> [usize; 3] {
        let mut quota = [0; 3];
        let mut room = self.limit;
        loop {
            let wanting: Vec<usize> = (0..3).filter(|&k| quota[k] < self.counts[k]).collect();
            if wanting.is_empty() || room < wanting.len() {
                return quota;
            }
            let share = room / wanting.len();
            for k in wanting {
                let take = share.min(self.counts[k] - quota[k]);
                quota[k] += take;
                room -= take;
            }
        }
    }
}
