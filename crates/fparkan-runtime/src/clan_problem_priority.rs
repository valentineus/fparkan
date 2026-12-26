use fparkan_script::{Handler2Record, Handler2RecordKey};
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct StartPass {
    attempted: BTreeSet<Handler2RecordKey>,
    stalled: bool,
}

impl StartPass {
    pub(super) fn next_batch(
        &mut self,
        records: &[Handler2Record],
        in_progress: impl Fn(Handler2RecordKey) -> bool,
    ) -> Vec<Handler2Record> {
        if self.stalled {
            return Vec::new();
        }

        let mut highest = 0.0;
        let mut batch = Vec::new();
        for record in records {
            if record.scalar_1 <= 0.0
                || self.attempted.contains(&record.key)
                || in_progress(record.key)
            {
                continue;
            }
            if record.scalar_1 > highest {
                highest = record.scalar_1;
                batch.clear();
            }
            if record.scalar_1 == highest {
                batch.push(record.clone());
            }
        }
        self.attempted.extend(batch.iter().map(|record| record.key));
        batch.reverse();
        batch
    }

    pub(super) fn stop_after_batch(&mut self) {
        self.stalled = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fparkan_script::{Handler2RecordInput, Handler2RecordScheduler};

    #[test]
    fn tied_requests_follow_reused_physical_slots() {
        let input = |key, payload| Handler2RecordInput {
            word_0: 3,
            scalar_1: 1.0,
            word_2: 1,
            word_3: 1,
            argument_0: key,
            argument_1: 0,
            argument_2: payload,
        };
        let mut queue = Handler2RecordScheduler::default();
        for (key, payload) in [(0x80000010, 101), (0x80000020, 102), (0x80000030, 103)] {
            queue.submit(input(key, payload));
        }
        queue.remove(input(0x80000020, 102).into());
        queue.submit(input(0x80000040, 104));
        let batch = StartPass::default().next_batch(queue.records(), |_| false);
        let keys: Vec<_> = batch
            .iter()
            .rev()
            .map(|record| record.key.argument_0)
            .collect();
        assert_eq!(keys, [0x80000010, 0x80000040, 0x80000030]);
    }

    #[test]
    fn attempts_all_tied_requests_and_keeps_lower_weights_waiting_if_one_stalls() {
        let mut queue = Handler2RecordScheduler::default();
        for (kind, weight) in [(1, 5.0), (2, 5.0), (3, 1.0), (4, 0.0), (5, -1.0)] {
            submit(&mut queue, kind, weight);
        }
        let mut pass = StartPass::default();
        let mut batch = pass.next_batch(queue.records(), |_| false);
        assert_eq!(batch.pop().unwrap().key.word_0, 1);
        pass.stop_after_batch();
        assert_eq!(batch.pop().unwrap().key.word_0, 2);
        assert!(batch.is_empty());
        assert!(pass.next_batch(queue.records(), |_| false).is_empty());
        let mut next_pass = StartPass::default();
        assert_eq!(
            kinds(next_pass.next_batch(queue.records(), |key| key.word_0 == 2)),
            [1]
        );
    }

    #[test]
    fn reselects_from_live_weights_after_a_batch_advances() {
        let mut queue = Handler2RecordScheduler::default();
        for (kind, weight) in [(1, 5.0), (2, 5.0), (3, 1.0), (4, 8.0)] {
            submit(&mut queue, kind, weight);
        }
        let mut pass = StartPass::default();
        assert_eq!(
            kinds(pass.next_batch(queue.records(), |key| key.word_0 == 4)),
            [1, 2]
        );
        submit(&mut queue, 5, 7.0);
        for expected in [5, 3] {
            assert_eq!(
                kinds(pass.next_batch(queue.records(), |key| key.word_0 == 4)),
                [expected]
            );
        }
        assert!(pass
            .next_batch(queue.records(), |key| key.word_0 == 4)
            .is_empty());
    }

    fn kinds(batch: Vec<Handler2Record>) -> Vec<u32> {
        batch.iter().rev().map(|record| record.key.word_0).collect()
    }

    fn submit(queue: &mut Handler2RecordScheduler, word_0: u32, scalar_1: f32) {
        queue.submit(Handler2RecordInput {
            word_0,
            scalar_1,
            word_2: 0,
            word_3: 0,
            argument_0: 0,
            argument_1: 0,
            argument_2: 0,
        });
    }
}
