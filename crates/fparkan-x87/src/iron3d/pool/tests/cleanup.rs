use std::panic::{catch_unwind, AssertUnwindSafe};

use super::super::{
    cleanup_event_strings_60c69, construct_string_11020, release_event_string, Heap,
    SECOND_RELEASE_SITES,
};
use super::{parse, LIVE};

struct Capture {
    index: u32,
    this: u32,
    start: [u32; 31],
    one: [u32; 33],
    two: [u32; 35],
    end: [u32; 35],
    mid: [u32; 31],
    fin: [u32; 31],
}

impl Capture {
    fn from_row(row: &str) -> Self {
        let words = parse(row, "L");
        assert_eq!(words.len(), 206);
        Self {
            index: words[0],
            this: words[7],
            start: words[10..41].try_into().unwrap(),
            one: words[41..74].try_into().unwrap(),
            two: words[74..109].try_into().unwrap(),
            end: words[109..144].try_into().unwrap(),
            mid: words[144..175].try_into().unwrap(),
            fin: words[175..206].try_into().unwrap(),
        }
    }

    fn seed(&self) -> (Heap, [u32; 19]) {
        let mut heap = Heap::default();
        self.add_blocks(&mut heap);
        (heap, self.end[..19].try_into().unwrap())
    }

    fn add_blocks(&self, heap: &mut Heap) {
        let m = &self.end;
        for (address, data) in [
            (m[0], &m[19..21]),
            (m[19], &m[21..23]),
            (m[21], &m[23..25]),
            (self.this, &m[25..31]),
            (m[25], &m[31..33]),
            (m[28], &m[33..35]),
        ] {
            assert!(address != 0, "L {:x}, null capture address", self.index);
            assert!(
                heap.blocks.insert(address, data.to_vec()).is_none(),
                "L {:x}, repeated capture address {address:#x}",
                self.index
            );
        }
    }

    // Update only the bytes recorded at the native breakpoint. Blocks no
    // longer on the three-node list remain in the heap with their last bytes.
    fn apply(&self, heap: &mut Heap, pool: &mut [u32; 19], snapshot: &[u32]) {
        pool.copy_from_slice(&snapshot[..19]);
        for (address, data) in [
            (snapshot[0], &snapshot[19..21]),
            (snapshot[19], &snapshot[21..23]),
            (snapshot[21], &snapshot[23..25]),
            (self.this, &snapshot[25..31]),
        ] {
            heap.blocks
                .get_mut(&address)
                .unwrap_or_else(|| panic!("L {:x}, uncaptured block {address:#x}", self.index))
                .copy_from_slice(data);
        }
        for (i, data) in snapshot[31..].chunks_exact(2).enumerate() {
            let address = snapshot[25 + i * 3];
            heap.blocks.get_mut(&address).unwrap().copy_from_slice(data);
        }
    }

    fn verify(&self, heap: &Heap, pool: &[u32; 19], before: &Heap, snapshot: &[u32], stage: &str) {
        let mut expected = before.clone();
        let mut expected_pool = [0; 19];
        self.apply(&mut expected, &mut expected_pool, snapshot);
        assert_eq!(pool, &expected_pool, "L {:x}, {stage}, pool", self.index);
        assert_eq!(heap, &expected, "L {:x}, {stage}, heap", self.index);
    }

    // The native trace shows three free links per snapshot. A pop exposes
    // one previously unseen tail block. Never overwrite an existing link.
    fn seed_free_links(&self, heap: &mut Heap) {
        for snapshot in [&self.start[..], &self.one, &self.two] {
            for (address, data) in [snapshot[0], snapshot[19], snapshot[21]]
                .into_iter()
                .zip(snapshot[19..25].chunks_exact(2))
            {
                heap.blocks.entry(address).or_insert_with(|| data.to_vec());
            }
        }
    }

    fn enter(&self, heap: &mut Heap, pool: &mut [u32; 19]) {
        // Only the caller's new stack frame is external input at re-entry.
        if let Some(old) = heap.blocks.insert(self.this, self.start[25..].to_vec()) {
            assert_eq!(old.len(), 6);
        }
        let before = heap.clone();
        self.verify(heap, pool, &before, &self.start, "entry");
        for (i, snapshot) in [&self.one[..], &self.two].into_iter().enumerate() {
            let at = self.this + 12 * i as u32;
            assert_eq!(construct_string_11020(heap, pool, at, &mut no_new), at);
            self.verify(heap, pool, &before, snapshot, "construct");
        }
    }

    fn leave(&self, heap: &mut Heap, pool: &mut [u32; 19]) {
        let before = heap.clone();
        self.verify(heap, pool, &before, &self.end, "before cleanup");
        let (mut mid_heap, mut mid_pool) = (before.clone(), *pool);
        release_event_string(
            &mut mid_heap,
            &mut mid_pool,
            self.this + 12,
            SECOND_RELEASE_SITES,
            &mut no_delete,
        );
        self.verify(&mid_heap, &mid_pool, &before, &self.mid, "nested mid");
        cleanup_event_strings_60c69(heap, pool, self.this, &mut no_delete);
        self.verify(heap, pool, &before, &self.fin, "nested fin");
    }
}

fn no_new(_: &mut Heap, _: &mut [u32; 19], site: u32, size: u32) -> u32 {
    panic!("unexpected CRT allocation at {site:#x} for {size} bytes");
}

fn no_delete(_: &mut Heap, _: &mut [u32; 19], site: u32, base: u32) {
    panic!("unexpected CRT delete at {site:#x} for {base:#x}");
}

pub(super) fn check(row: &str, index: usize) {
    let capture = Capture::from_row(row);
    assert_eq!(capture.index as usize, index);
    let (before, pool) = capture.seed();

    let (mut heap, mut actual_pool) = (before.clone(), pool);
    release_event_string(
        &mut heap,
        &mut actual_pool,
        capture.this.wrapping_add(12),
        SECOND_RELEASE_SITES,
        &mut no_delete,
    );
    capture.verify(&heap, &actual_pool, &before, &capture.mid, "mid");

    let (mut heap, mut actual_pool) = (before.clone(), pool);
    cleanup_event_strings_60c69(&mut heap, &mut actual_pool, capture.this, &mut no_delete);
    capture.verify(&heap, &actual_pool, &before, &capture.fin, "fin");
}

const VECTORS: &str = r#"L 2 170d 1b000002 1 87c6 3ba4b58 3ba4b58 1af040 1af040 1af04c 3ba81c0 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 3ba99a8 455255 3ba4a90 206c0072 bcfb150 0 1 b06c2885 0 5c0 170 3f 3ba99a8 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 3ba4a90 206c0072 bcfb150 0 bcfb148 376461 3ba81c0 3ba81c0 3ba81c8 5c0 170 3f 3ba9900 455255 3ba4a90 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 bcfb150 0 bcfb148 376461 bcfb140 6e650065 3ba81c0 3ba81c0 3ba81c8 3ba99a8 3ba99a8 3ba99b0 3ba9900 455255 3ba4a00 206c0072 3ba4a90 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 bcfb150 0 bcfb148 376461 bcfb140 6e650065 3ba81c0 3ba81c0 3ba81c8 3ba99a8 3ba99a8 3ba99b0 3ba9900 455255 3ba4a00 206c0072 3ba99a8 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 3ba4a90 206c0072 bcfb150 0 bcfb148 376461 3ba81c0 3ba81c0 3ba81c8 3ba99a8 3ba99a8 3ba99b0 3ba81c0 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 3ba99a8 455255 3ba4a90 206c0072 bcfb150 0 3ba81c0 3ba81c0 3ba81c8 3ba99a8 3ba99a8 3ba99b0
L 4 19a1 13000004 1 82ef 3ba4b58 3ba4b58 1aed64 1aed64 1aed70 bcfbc68 bcf1bc8 bcfb918 bcfb318 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb760 bce8e38 bcff9b0 3ba6488 bce8258 11108 bd5a018 bd5b2f0 3ba9958 3baddf0 3ba9960 3badbd0 3ba81c0 5f5445 0 80 20 1aeda8 770dd8b4 1 3ba9958 bcf1bc8 bcfb918 bcfb318 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb760 bce8e38 bcff9b0 3ba6488 bce8258 11108 bd5a018 bd5b2f0 3ba9960 3badbd0 3ba81c0 5f5445 3ba99a8 455255 bcfbc68 bcfbc68 bcfbc70 1aeda8 770dd8b4 1 3ba9900 3baddf0 3ba9960 bcf1bc8 bcfb918 bcfb318 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb760 bce8e38 bcff9b0 3ba6488 bce8258 11108 bd5a018 bd5b2f0 3ba81c0 5f5445 3ba99a8 455255 3ba4a90 206c0072 bcfbc68 bcfbc68 bcfbc70 3ba9958 3ba9958 3ba9960 3ba9900 3baddf0 3ba9900 3badbd0 3ba4a90 bcf1bf8 bcfb900 bcfb318 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb760 bce8e38 bcff9b0 3ba6488 bce8258 11108 bd5a018 bd5b2f0 bcfb150 0 bcfb148 376461 bcfb140 6e650065 bcfbc68 bcfbc68 bcfbc70 3ba9958 3ba9958 3ba9960 3ba9900 3baddf0 3ba9900 3badbd0 3ba9958 bcf1bf8 bcfb900 bcfb318 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb760 bce8e38 bcff9b0 3ba6488 bce8258 11108 bd5a018 bd5b2f0 3ba4a90 3badbd0 bcfb150 0 bcfb148 376461 bcfbc68 bcfbc68 bcfbc70 3ba9958 3ba9958 3ba9960 bcfbc68 bcf1bf8 bcfb900 bcfb318 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb760 bce8e38 bcff9b0 3ba6488 bce8258 11108 bd5a018 bd5b2f0 3ba9958 3baddf0 3ba4a90 3badbd0 bcfb150 0 bcfbc68 bcfbc68 bcfbc70 3ba9958 3ba9958 3ba9960
L 13 4921 19000010 2 13ab2 3ba4b58 3ba4b58 1afbc0 1afbc0 1afbcc bcfb100 bcf15f8 bcfb9a8 3ba0e68 bd59cf8 bceae88 3ba1188 bd5a098 bcf73a8 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce82d8 12358 bd65f80 bd66af0 bcfb130 756e65 bd5a688 0 bd5a668 6500 bcbd551f 4440371d beff4a17 bf5da92e 3d2497cb 43a6a45c bcfb130 bcf15f8 bcfb9a8 3ba0e68 bd59cf8 bceae88 3ba1188 bd5a098 bcf73a8 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce82d8 12358 bd65f80 bd66af0 bd5a688 0 bd5a668 6500 bd5a828 756e65 bcfb100 bcfb100 bcfb108 bf5da92e 3d2497cb 43a6a45c bcfb100 756e65 bd5a688 bcf15f8 bcfb9a8 3ba0e68 bd59cf8 bceae88 3ba1188 bd5a098 bcf73a8 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce82d8 12358 bd65f80 bd66af0 bd5a668 6500 bd5a828 756e65 bd5a820 7468 bcfb100 bcfb100 bcfb108 bcfb130 bcfb130 bcfb138 bcfb100 756e65 bd5a600 0 bd5a688 bcf15f8 bcfb9a8 3ba0e68 bd59cf8 bceae88 3ba1188 bd5a098 bcf73a8 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce82d8 12358 bd65f80 bd66af0 bd5a668 6500 bd5a828 756e65 bd5a820 7468 bcfb100 bcfb100 bcfb108 bcfb130 bcfb130 bcfb138 bcfb100 756e65 bd5a600 0 bcfb130 bcf15f8 bcfb9a8 3ba0e68 bd59cf8 bceae88 3ba1188 bd5a098 bcf73a8 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce82d8 12358 bd65f80 bd66af0 bd5a688 0 bd5a668 6500 bd5a828 756e65 bcfb100 bcfb100 bcfb108 bcfb130 bcfb130 bcfb138 bcfb100 bcf15f8 bcfb9a8 3ba0e68 bd59cf8 bceae88 3ba1188 bd5a098 bcf73a8 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce82d8 12358 bd65f80 bd66af0 bcfb130 756e65 bd5a688 0 bd5a668 6500 bcfb100 bcfb100 bcfb108 bcfb130 bcfb130 bcfb138
L 86 11a90 1500000c 2 885b 3ba4b58 3ba4b58 1afdb8 1afdb8 1afdc4 3ba9960 bcf1bc8 bcf17c8 3ba0e48 3ba6f78 bceae28 bcfba38 bd5a0d8 bcf7360 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce8258 12358 bd65f80 bd66af0 3ba4a90 5f5445 bcfb150 0 bcfb148 376461 770e318b 0 1afe44 770cccd0 c7601d05 fffffffe 3ba4a90 bcf1bc8 bcf17c8 3ba0e48 3ba6f78 bceae28 bcfba38 bd5a0d8 bcf7360 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce8258 12358 bd65f80 bd66af0 bcfb150 0 bcfb148 376461 bcfb078 6e650065 3ba9960 3ba9960 3ba9968 770cccd0 c7601d05 fffffffe 3ba4a00 5f5445 bcfb150 bcf1bc8 bcf17c8 3ba0e48 3ba6f78 bceae28 bcfba38 bd5a0d8 bcf7360 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce8258 12358 bd65f80 bd66af0 bcfb148 376461 bcfb078 6e650065 bcfb080 3634203d 3ba9960 3ba9960 3ba9968 3ba4a90 3ba4a90 3ba4a98 3ba4a00 5f5445 bcfb100 0 bcfb150 bcf1bc8 bcf17c8 3ba0e48 3ba6f78 bceae28 bcfba38 bd5a0d8 bcf7360 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce8258 12358 bd65f80 bd66af0 bcfb148 376461 bcfb078 6e650065 bcfb080 3634203d 3ba9960 3ba9960 3ba9968 3ba4a90 3ba4a90 3ba4a98 3ba4a00 5f5445 bcfb100 0 3ba4a90 bcf1bc8 bcf17c8 3ba0e48 3ba6f78 bceae28 bcfba38 bd5a0d8 bcf7360 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce8258 12358 bd65f80 bd66af0 bcfb150 0 bcfb148 376461 bcfb078 6e650065 3ba9960 3ba9960 3ba9968 3ba4a90 3ba4a90 3ba4a98 3ba9960 bcf1bc8 bcf17c8 3ba0e48 3ba6f78 bceae28 bcfba38 bd5a0d8 bcf7360 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce8258 12358 bd65f80 bd66af0 3ba4a90 5f5445 bcfb150 0 bcfb148 376461 3ba9960 3ba9960 3ba9968 3ba4a90 3ba4a90 3ba4a98"#;

#[test]
fn cleanup_matches_native_literals() {
    assert_eq!(VECTORS.lines().count(), 4);
    for (row, index) in LIVE.lines().take(2).zip([0, 1]) {
        check(row, index);
    }
    for (row, index) in VECTORS.lines().zip([2, 4, 0x13, 0x86]) {
        check(row, index);
    }
}

fn replay_nested([parent, first, second, next]: [&str; 4]) {
    let [parent, first, second, next] = [parent, first, second, next].map(Capture::from_row);
    assert_eq!((parent.index, first.index, second.index), (0, 1, 2));
    assert_ne!(parent.this, first.this);
    assert_eq!(first.this, second.this);
    let mut heap = Heap::default();
    let mut pool = parent.start[..19].try_into().unwrap();
    parent.seed_free_links(&mut heap);
    first.seed_free_links(&mut heap);
    parent.enter(&mut heap, &mut pool);
    let held = heap.clone();
    for child in [first, second] {
        child.enter(&mut heap, &mut pool);
        child.leave(&mut heap, &mut pool);
        for (address, words) in &held.blocks {
            assert_eq!(&heap.blocks[address], words, "child L{:x}", child.index);
        }
    }
    parent.leave(&mut heap, &mut pool);
    next.enter(&mut heap, &mut pool);
    next.leave(&mut heap, &mut pool);
}

#[test]
fn cleanup_nested_returns_share_heap_and_pool() {
    let mut rows = LIVE.lines();
    let parent = rows.next().unwrap();
    let first = rows.next().unwrap();
    let second = VECTORS.lines().next().unwrap();
    // The next entry reuses the same two buffers. The full trace supplies
    // the new caller's actual stack bytes instead of replaying L0.
    replay_nested([parent, first, second, parent]);
}

pub(super) fn check_lifetimes(trace: &str) {
    let mut rows = trace.lines();
    replay_nested(std::array::from_fn(|_| rows.next().unwrap()));
}

#[test]
fn second_constructor_fault_preserves_the_first_live_allocation() {
    // G2 has two writable words at the end of the mapping. Place a complete
    // first descriptor immediately before them and use the native L0 pool.
    let parent = Capture::from_row(LIVE.lines().next().unwrap());
    let mut heap = Heap::default();
    let mut pool = parent.start[..19].try_into().unwrap();
    parent.seed_free_links(&mut heap);
    const GUARD: u32 = 0x3c48_8000;
    let this = GUARD - 20;
    heap.blocks.insert(this, vec![u32::MAX; 5]);
    assert_eq!(
        construct_string_11020(&mut heap, &mut pool, this, &mut no_new),
        this
    );
    assert_eq!(&heap.blocks[&this][..3], &parent.one[25..28]);
    assert_eq!(pool, parent.one[..19]);
    let mut expected = heap.clone();
    expected.blocks.get_mut(&this).unwrap()[3..].fill(0);
    let error = catch_unwind(AssertUnwindSafe(|| {
        construct_string_11020(&mut heap, &mut pool, this + 12, &mut no_new)
    }))
    .expect_err("second descriptor ends in the guard page");
    assert_eq!(
        error.downcast_ref::<String>().unwrap(),
        "iron3d.dll RVA 0x11050: access to unmapped write address 0x3c488000"
    );
    assert_eq!(heap, expected);
    assert_eq!(pool, parent.one[..19]);
}

fn descriptor(words: [u32; 6]) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(0x1000, words.to_vec());
    heap
}

#[test]
fn cleanup_null_and_crt_paths_preserve_order_and_reread() {
    let mut heap = descriptor([0, 0xdead, 0xffff_ffff, 0, 0xbeef, 0x1234]);
    let before = heap.clone();
    let mut pool = [0x7654; 19];
    cleanup_event_strings_60c69(&mut heap, &mut pool, 0x1000, &mut no_delete);
    assert_eq!(heap, before);
    assert_eq!(pool, [0x7654; 19]);

    let mut heap = descriptor([0x9000, 0xdead, 0x9100, 0xa000, 0xbeef, 0xa081]);
    let mut calls = Vec::new();
    let mut delete = |heap: &mut Heap, pool: &mut [u32; 19], site, base| {
        calls.push((site, base));
        if site == 0x60c84 {
            heap.set_word(0x1000, 0xb000, 0);
            heap.set_word(0x1008, 0xb081, 0);
            pool[18] = 0xabcd;
        }
    };
    cleanup_event_strings_60c69(&mut heap, &mut pool, 0x1000, &mut delete);
    assert_eq!(calls, [(0x60c84, 0xa000), (0x60cba, 0xb000)]);
    assert_eq!(
        heap,
        descriptor([0xb000, 0xdead, 0xb081, 0xa000, 0xbeef, 0xa081])
    );
    assert_eq!(pool[18], 0xabcd);
}

fn fault(heap: &mut Heap, pool: &mut [u32; 19], expected: &str) {
    let panic = catch_unwind(AssertUnwindSafe(|| {
        cleanup_event_strings_60c69(heap, pool, 0x1000, &mut no_delete);
    }))
    .expect_err("expected address fault");
    assert_eq!(panic.downcast_ref::<String>().unwrap(), expected);
}

#[test]
fn cleanup_size_and_address_boundaries() {
    // A 128-byte release uses class 15. The second descriptor is null.
    let mut heap = descriptor([0x9000, 0xdead, 0x9080, 0, 0xbeef, 0]);
    heap.blocks.insert(0x9000, vec![0x1234, 0x5678]);
    let mut pool = [0; 19];
    pool[15] = 0x7770;
    let mut expected = heap.clone();
    expected.set_word(0x9000, 0x7770, 0);
    cleanup_event_strings_60c69(&mut heap, &mut pool, 0x1000, &mut no_delete);
    assert_eq!(heap, expected);
    assert_eq!(pool[15], 0x9000);

    // A non-null zero-size string underflows the free-list index.
    let mut heap = descriptor([0, 0, 0, 0x9000, 0, 0x9000]);
    let before = heap.clone();
    let mut pool = [0; 19];
    fault(
        &mut heap,
        &mut pool,
        "iron3d.dll RVA 0x60c8d: access to unmapped read address 0x90109024",
    );
    assert_eq!(heap, before);
    assert_eq!(pool, [0; 19]);

    // The descriptor is read before the null check.
    let mut heap = Heap::default();
    heap.blocks.insert(0x100c, vec![0]);
    let before = heap.clone();
    fault(
        &mut heap,
        &mut pool,
        "iron3d.dll RVA 0x60c6d: access to unmapped read address 0x1014",
    );
    assert_eq!(heap, before);

    let mut heap = descriptor([0, 0, 0, 0x9000, 0, 0x9008]);
    heap.map_view(0x10000, std::sync::Arc::from([0u8; 8]));
    heap.blocks.get_mut(&0x1000).unwrap()[3] = 0x10000;
    heap.blocks.get_mut(&0x1000).unwrap()[5] = 0x10008;
    let before = heap.clone();
    fault(
        &mut heap,
        &mut pool,
        "iron3d.dll RVA 0x60c9b: access to unmapped write address 0x10000",
    );
    assert_eq!(heap, before);
    assert_eq!(pool, [0; 19]);
}

#[test]
fn cleanup_small_sizes_and_wrapping_end() {
    for (base, size, index) in [
        (0x9000u32, 1, 0),
        (0x9000, 8, 0),
        (0x9000, 9, 1),
        (0x9000, 128, 15),
        (0xffff_fff8, 8, 0),
    ] {
        let mut heap = descriptor([base, 0xdead, base.wrapping_add(size), 0, 0xbeef, 0]);
        heap.blocks.insert(base, vec![0x1234, 0x5678]);
        let mut pool = [0x7770; 19];
        let mut expected_pool = pool;
        expected_pool[index] = base;
        let mut expected_heap = heap.clone();
        expected_heap.set_word(base, 0x7770, 0);
        cleanup_event_strings_60c69(&mut heap, &mut pool, 0x1000, &mut no_delete);
        assert_eq!(heap, expected_heap, "base {base:#x}, size {size}");
        assert_eq!(pool, expected_pool, "base {base:#x}, size {size}");
    }
}

#[test]
fn cleanup_first_write_fault_keeps_second_release() {
    let mut heap = descriptor([0x10000, 0xdead, 0x10008, 0x9000, 0xbeef, 0x9008]);
    heap.blocks.insert(0x9000, vec![0x1234, 0x5678]);
    heap.map_view(0x10000, std::sync::Arc::from([0u8; 8]));
    let mut expected_heap = heap.clone();
    expected_heap.set_word(0x9000, 0x7770, 0);
    let mut pool = [0x7770; 19];
    fault(
        &mut heap,
        &mut pool,
        "iron3d.dll RVA 0x60cd1: access to unmapped write address 0x10000",
    );
    let mut expected_pool = [0x7770; 19];
    expected_pool[0] = 0x9000;
    assert_eq!(heap, expected_heap);
    assert_eq!(pool, expected_pool);
}

#[test]
fn cleanup_second_release_can_clear_first_descriptor_base() {
    const CANARY: u32 = 0xcafe_babe;
    let mut heap = descriptor([0x9000, CANARY, 0x9008, 0x1000, CANARY, 0x1008]);
    let mut pool = [0; 19];
    cleanup_event_strings_60c69(&mut heap, &mut pool, 0x1000, &mut no_delete);
    assert_eq!(
        heap,
        descriptor([0, CANARY, 0x9008, 0x1000, CANARY, 0x1008])
    );
    let mut expected_pool = [0; 19];
    expected_pool[0] = 0x1000;
    assert_eq!(pool, expected_pool);
}
