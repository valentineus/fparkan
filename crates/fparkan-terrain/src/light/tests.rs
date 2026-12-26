use super::*;

const OWNER: u32 = 0x3d600400;
const ROWS: u32 = 0x3d601000;
const WORLD: u32 = 0x3d605000;
const TRANSFORM: u32 = 0x3d605100;
const MATRIX: u32 = 0x3d605200;
const FAST: u32 = 0x3d605300;
const SELECTORS: u32 = 0x3d606000;
const MOVED: u32 = 0x3d607000;
const GUARD: u32 = 0x3d608000;
const FILL: u32 = 0xa5a5a5a5;
const MASK_WORDS: [u32; 12] = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048];
const LIVE: [[u32; 3]; 8] = [
    [0, 0xbf800000, 0],
    [0, 0x3f800000, 0],
    [0x3f800000, 0, 0],
    [0xbf800000, 0, 0],
    [0, 0, 0xbf800000],
    [0, 0, 0x3f800000],
    [0xbf800000, 0x3f800000, 0xbf800000],
    [0x3f800000, 0xbf800000, 0x3f800000],
];

struct Fixture {
    next_rows: u32,
    allocations: Vec<(u32, u32)>,
    frees: Vec<(u32, u32)>,
    world_calls: u32,
    matrix_calls: u32,
    incoming: u32,
    rebind: bool,
    fail_size: Option<u32>,
    after_new: Option<(u32, Vec<(u32, u32)>)>,
    after_free: Vec<(u32, u32)>,
    replace_on_stop: bool,
}

impl LightAllocator for Fixture {
    fn light_new(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32 {
        self.allocations.push((bytes, rva));
        if self.fail_size == Some(bytes) {
            return 0;
        }
        let address = if bytes == 0x20 {
            OWNER
        } else {
            let address = self.next_rows;
            self.next_rows += 0x10000;
            address
        };
        assert!(heap
            .blocks
            .insert(address, vec![0xbaadf00d; bytes as usize / 4])
            .is_none());
        if self
            .after_new
            .as_ref()
            .is_some_and(|(size, _)| *size == bytes)
        {
            for (field, value) in self.after_new.take().unwrap().1 {
                heap.set_word(field, value, 0);
            }
        }
        address
    }

    fn light_delete(&mut self, heap: &mut Heap, address: u32, rva: u32) {
        self.frees.push((address, rva));
        if address != 0 {
            assert!(heap.blocks.remove(&address).is_some());
        }
        for (field, value) in self.after_free.drain(..) {
            heap.set_word(field, value, 0);
        }
    }
}

impl LightHost for Fixture {
    fn query_world(
        &mut self,
        heap: &mut Heap,
        world: u32,
        iid: u32,
        out: u32,
    ) -> Result<u32, LightError> {
        assert_eq!((world, iid, out), (WORLD, 6, OWNER + 8));
        self.world_calls += 1;
        heap.set_word(out, TRANSFORM, 0);
        Ok(1)
    }

    fn get_matrix(
        &mut self,
        heap: &mut Heap,
        _: &mut LightGlobals,
        _: &mut u32,
        receiver: u32,
        selector: u32,
        out: &mut u32,
    ) -> Result<u32, LightError> {
        assert_eq!((receiver, selector), (TRANSFORM, 2));
        self.matrix_calls += 1;
        self.incoming = *out;
        *out = MATRIX;
        if self.rebind {
            heap.set_word(OWNER + 0xc, MOVED, 0);
        }
        Ok(0xabcd0000)
    }

    fn set_mode(
        &mut self,
        heap: &mut Heap,
        table: u32,
        owner: u32,
        id: u32,
        value: u32,
    ) -> Result<u32, LightError> {
        assert_eq!(table, VTABLE);
        if self.replace_on_stop {
            heap.blocks.insert(owner + 0xc, vec![MOVED]);
            return Ok(0x1234);
        }
        set_mode_4c1d0(heap, owner, id, value)
    }
}

fn fixture(guarded_owner: bool) -> (Fixture, Heap, LightGlobals) {
    let mut heap = Heap::default();
    if guarded_owner {
        heap.blocks.insert(OWNER - 4, vec![FILL; 10]);
    }
    heap.blocks.insert(
        SELECTORS,
        (0..41).map(|i| if i == 1 { 1 } else { i + 3 }).collect(),
    );
    heap.blocks.insert(
        MATRIX,
        vec![
            0x40000000, 0, 0, 0x40800000, 0, 0x40400000, 0, 0x40a00000, 0, 0, 0xbf800000,
            0x40c00000, 0, 0, 0, 0x3f800000,
        ],
    );
    let mut fast = vec![0; 36];
    fast[0x8c / 4] = 0x1001ca00;
    heap.blocks.insert(FAST, fast);
    heap.blocks.insert(MOVED, vec![0x11111111; 20 * 23]);
    let mut globals = LightGlobals {
        fast_proc_640f8: FAST,
        ..LightGlobals::default()
    };
    sync_mask_4c9f0(&mut globals, &MASK_WORDS);
    let host = Fixture {
        next_rows: ROWS,
        allocations: Vec::new(),
        frees: Vec::new(),
        world_calls: 0,
        matrix_calls: 0,
        incoming: 0,
        rebind: false,
        fail_size: None,
        after_new: None,
        after_free: Vec::new(),
        replace_on_stop: false,
    };
    (host, heap, globals)
}

fn seed(heap: &mut Heap, base: u32, mask: u32) {
    for i in 0..20 {
        for j in 0..23 {
            heap.set_word(base + i * ROW_BYTES + j * 4, 0xa5000000 | (i << 8) | j, 0);
        }
        let row = row_address(base, i);
        for (offset, value) in [(0, 0x50), (0x4c, 0), (0x50, 0), (0x58, mask)] {
            heap.set_word(row + offset, value, 0);
        }
    }
}

fn owner_words(heap: &Heap) -> Vec<u32> {
    let mut words: Vec<_> = (0..8).map(|i| heap.word(OWNER + i * 4, 0)).collect();
    if words[3] != 0 {
        words[3] = ROWS;
    }
    words
}

fn scenario() -> Vec<(&'static str, Vec<u32>)> {
    let mut lines = Vec::new();
    {
        let (_, mut heap, globals) = fixture(false);
        heap.blocks.insert(GUARD, vec![FILL; 25]);
        assert_eq!(
            construct_row_4ca60(&mut heap, &globals, GUARD + 4),
            Ok(GUARD + 4)
        );
        let mut words = vec![globals.mask_733f8];
        words.extend_from_slice(&heap.blocks[&GUARD]);
        lines.push(("R", words));
    }
    {
        let (mut host, mut heap, mut globals) = fixture(false);
        assert_eq!(
            create_4bd40(&mut host, &mut heap, &mut globals, 0, 0, 0, None),
            Ok(OWNER)
        );
        let owner = owner_words(&heap);
        let base = heap.word(OWNER + 0xc, 0);
        lines.push((
            "F",
            vec![
                owner[4],
                owner[5],
                owner[6],
                owner[7],
                heap.word(base, 0),
                heap.word(base + 0x58, 0),
            ],
        ));
    }
    for count in [0, 21, 41, 2] {
        let (mut host, mut heap, mut globals) = fixture(true);
        let world = if count == 0 { 0 } else { WORLD };
        assert_eq!(
            construct_4bd70(
                &mut host,
                &mut heap,
                &mut globals,
                OWNER,
                count,
                SELECTORS,
                world,
                Some(0x7fa12345)
            ),
            Ok(OWNER)
        );
        let owner = owner_words(&heap);
        assert_eq!(
            (owner[4], owner[5], owner[6], owner[7]),
            (count, if count > 20 { count + 20 } else { 20 }, 0, 0)
        );
        assert_eq!(owner[2], if count == 0 { FILL } else { TRANSFORM });
        let guard = &heap.blocks[&(OWNER - 4)];
        assert_eq!((guard[0], guard[9]), (FILL, FILL));
        let mut words = vec![count, guard[0]];
        words.extend(owner.iter());
        words.extend([guard[9], host.world_calls]);
        let base = heap.word(OWNER + 0xc, 0);
        for i in 0..owner[5] {
            let row = row_address(base, i);
            words.extend([heap.word(row, 0), heap.word(row + 0x58, 0)]);
        }
        for i in 0..count {
            let row = row_address(base, i);
            assert_eq!(heap.word(row + 0x14, 0), 0x7fa12345);
            words.push(heap.word(row + 4, 0));
            for offset in [8, 0xc, 0x10, 0x14, 0x24, 0x28, 0x2c, 0x4c, 0x50] {
                words.push(heap.word(row + offset, 0));
            }
        }
        lines.push(("C", words));
    }
    {
        let (mut host, mut heap, mut globals) = fixture(true);
        assert_eq!(
            construct_4bd70(
                &mut host,
                &mut heap,
                &mut globals,
                OWNER,
                2,
                SELECTORS,
                WORLD,
                Some(0x7fa12345)
            ),
            Ok(OWNER)
        );
        seed(&mut heap, ROWS, globals.mask_733f8);
        assert_eq!(
            allocate_4c600(&mut host, &mut heap, &globals, OWNER, 3),
            Ok(2)
        );
        let row = row_address(ROWS, 2);
        let mut mxcsr = 0x1f80;
        let mut trace = Vec::new();
        trace.push(
            set_color_4c0b0(
                &mut heap,
                OWNER,
                2,
                [0x80000000, 0x3f000000, 0x3db33333, 0x7fa1b2c3],
            )
            .unwrap(),
        );
        for (mode, direction) in [
            (0, [0x3f800000, 0x40000000, 0x40400000]),
            (1, [0x40400000, 0x3f800000, 0x40000000]),
            (2, [0x3f800000, 0x40000000, 0x40400000]),
        ] {
            trace.push(
                set_direction_4c4d0(
                    &mut host,
                    &mut heap,
                    &mut globals,
                    &mut mxcsr,
                    OWNER,
                    2,
                    mode,
                    direction,
                )
                .unwrap(),
            );
        }
        trace.push(set_bit_4c840(&mut heap, OWNER, 2, 0).unwrap() - row);
        trace.push(set_mode_4c1d0(&mut heap, OWNER, 2, 1).unwrap());
        trace.push(set_flags_4c670(&mut host, &mut heap, OWNER, 2, 0xc0000000).unwrap());
        trace.push(set_flags_4c670(&mut host, &mut heap, OWNER, 2, 0xa0000000).unwrap());
        for value in [0, 0, 1, 0] {
            trace.push(set_mode_4c1d0(&mut heap, OWNER, 2, value).unwrap());
        }
        trace.push(set_bit_4c840(&mut heap, OWNER, 2, 1).unwrap() - row);
        trace.push(retire_4c750(&mut host, &mut heap, OWNER, 2).unwrap());
        trace.push(allocate_4c600(&mut host, &mut heap, &globals, OWNER, 4).unwrap());
        host.rebind = true;
        trace.push(
            set_direction_4c4d0(
                &mut host,
                &mut heap,
                &mut globals,
                &mut mxcsr,
                OWNER,
                2,
                2,
                [0x40400000, 0x3f800000, 0x40000000],
            )
            .unwrap(),
        );
        assert_eq!(heap.word(OWNER + 0xc, 0), MOVED);
        assert!(heap.blocks[&MOVED].iter().all(|&w| w == 0x11111111));
        assert_eq!(host.incoming, 2);
        heap.set_word(OWNER + 0xc, ROWS, 0);
        host.rebind = false;
        let mut words = vec![trace.len() as u32];
        words.extend(trace);
        words.extend([host.matrix_calls, host.incoming, mxcsr]);
        words.extend(owner_words(&heap));
        words.extend_from_slice(&heap.blocks[&ROWS]);
        words.extend_from_slice(&heap.blocks[&MOVED]);
        lines.push(("S", words));
        let mut words = Vec::new();
        for direction in LIVE {
            words.push(
                set_direction_4c4d0(
                    &mut host,
                    &mut heap,
                    &mut globals,
                    &mut mxcsr,
                    OWNER,
                    2,
                    2,
                    direction,
                )
                .unwrap(),
            );
            for offset in [0x24, 0x28, 0x2c] {
                words.push(heap.word(row + offset, 0));
            }
        }
        words.extend([host.matrix_calls, mxcsr]);
        lines.push(("L", words));
        for i in 3..41 {
            let base = heap.word(OWNER + 0xc, 0);
            let before = if i == 20 || i == 40 {
                Some(heap.blocks[&base].clone())
            } else {
                None
            };
            assert_eq!(
                allocate_4c600(&mut host, &mut heap, &globals, OWNER, i),
                Ok(i)
            );
            if let Some(before) = before {
                let base = heap.word(OWNER + 0xc, 0);
                assert_eq!(&heap.blocks[&base][..before.len()], before.as_slice());
                let row = row_address(base, i);
                lines.push((
                    "G",
                    vec![
                        heap.word(OWNER + 0x10, 0),
                        heap.word(OWNER + 0x14, 0),
                        heap.word(row, 0),
                        heap.word(row + 4, 0),
                        heap.word(row + 0x4c, 0),
                        heap.word(row + 0x50, 0),
                        heap.word(row + 0x58, 0),
                    ],
                ));
            }
        }
        assert_eq!(retire_4c750(&mut host, &mut heap, OWNER, 0), Ok(0));
        assert_eq!(
            allocate_4c600(&mut host, &mut heap, &globals, OWNER, 0x77),
            Ok(0)
        );
        let base = heap.word(OWNER + 0xc, 0);
        lines.push((
            "U",
            vec![
                heap.word(OWNER + 0x10, 0),
                heap.word(OWNER + 0x14, 0),
                heap.word(base + 4, 0),
                heap.word(base + 0x4c, 0),
                heap.word(base + 0x50, 0),
            ],
        ));
    }
    {
        let (mut host, mut heap, mut globals) = fixture(false);
        assert_eq!(
            create_4bd40(&mut host, &mut heap, &mut globals, 0, 0, WORLD, None),
            Ok(OWNER)
        );
        seed(&mut heap, ROWS, globals.mask_733f8);
        let mut words = Vec::new();
        let mut mxcsr = 0x1f80;
        for (i, direction) in LIVE.into_iter().enumerate() {
            let id = allocate_4c600(&mut host, &mut heap, &globals, OWNER, 3).unwrap();
            assert_eq!(id, i as u32);
            let row = row_address(ROWS, id);
            words.push(id);
            words.push(
                set_flags_4c670(
                    &mut host,
                    &mut heap,
                    OWNER,
                    id,
                    if i < 6 { 0x80000000 } else { 0x84000000 },
                )
                .unwrap(),
            );
            words.push(set_mode_4c1d0(&mut heap, OWNER, id, u32::from(i >= 6)).unwrap());
            words.push(set_bit_4c840(&mut heap, OWNER, id, 0).unwrap() - row);
            words.push(
                set_direction_4c4d0(
                    &mut host,
                    &mut heap,
                    &mut globals,
                    &mut mxcsr,
                    OWNER,
                    id,
                    0,
                    direction,
                )
                .unwrap(),
            );
            assert_eq!(
                heap.word(row + 0x50, 0),
                if i < 6 { 0x80000000 } else { 0x84000000 }
            );
        }
        let owner = owner_words(&heap);
        assert_eq!((owner[4], owner[5], owner[6], owner[7]), (8, 20, 2, 0));
        words.extend(owner);
        words.extend_from_slice(&heap.blocks[&ROWS]);
        lines.push(("M", words));
    }
    lines
}

#[test]
fn light_manager_vectors_and_lifetimes() {
    let lines = scenario();
    assert_eq!(
        lines.iter().map(|(tag, _)| *tag).collect::<Vec<_>>(),
        ["R", "F", "C", "C", "C", "C", "S", "L", "G", "G", "U", "M"]
    );
}

#[test]
fn constructor_growth_observes_allocator_and_delete_reentry() {
    let (mut host, mut heap, mut globals) = fixture(true);
    host.after_new = Some((
        41 * ROW_BYTES,
        vec![
            (OWNER + 0x14, 19),
            (OWNER + 0x10, 1),
            (row_address(ROWS, 18) + 0x30, 0xfeed0018),
            (row_address(ROWS, 19) + 0x30, 0xfeed0019),
        ],
    ));
    host.after_free = vec![(OWNER + 0x10, 2)];
    assert_eq!(
        construct_4bd70(
            &mut host,
            &mut heap,
            &mut globals,
            OWNER,
            21,
            SELECTORS,
            WORLD,
            Some(7)
        ),
        Ok(OWNER)
    );
    let base = heap.word(OWNER + 0xc, 0);
    assert_eq!(
        (heap.word(OWNER + 0x10, 0), heap.word(OWNER + 0x14, 0)),
        (23, 43)
    );
    assert_eq!(heap.word(row_address(base, 18) + 0x30, 0), 0xfeed0018);
    assert_eq!(heap.word(row_address(base, 19) + 0x30, 0), 0xbaadf00d);
    assert_eq!(heap.word(row_address(base, 22) + 0x14, 0), 7);
    assert_eq!(host.frees, [(ROWS, 0x4beed)]);
}

#[test]
fn append_growth_rereads_capacity_after_allocation_and_delete() {
    let (mut host, mut heap, mut globals) = fixture(false);
    create_4bd40(&mut host, &mut heap, &mut globals, 0, 0, 0, None).unwrap();
    heap.set_word(OWNER + 0x10, 20, 0);
    host.after_new = Some((
        40 * ROW_BYTES,
        vec![
            (OWNER + 0x14, 19),
            (row_address(ROWS, 18) + 0x30, 0xfeed0018),
            (row_address(ROWS, 19) + 0x30, 0xfeed0019),
        ],
    ));
    host.after_free = vec![(OWNER + 0x14, 17)];
    assert_eq!(
        append_4c900(&mut host, &mut heap, &globals, OWNER + 0xc),
        Ok(20)
    );
    let base = heap.word(OWNER + 0xc, 0);
    assert_eq!(
        (heap.word(OWNER + 0x10, 0), heap.word(OWNER + 0x14, 0)),
        (21, 37)
    );
    assert_eq!(heap.word(row_address(base, 18) + 0x30, 0), 0xfeed0018);
    assert_eq!(heap.word(row_address(base, 19) + 0x30, 0), 0xbaadf00d);
    assert_eq!(host.frees, [(ROWS, 0x4c9ab)]);
}

#[test]
fn append_inline_constructor_uses_the_signed_last_index() {
    let (mut host, mut heap, mut globals) = fixture(false);
    create_4bd40(&mut host, &mut heap, &mut globals, 0, 0, 0, None).unwrap();
    heap.set_word(OWNER + 0x10, 0x7fffffec, 0);
    heap.set_word(OWNER + 0x14, 0x7fffffec, 0);
    // The new capacity wraps its byte size to zero, but count - 1 is signed positive.
    assert_eq!(
        append_4c900(&mut host, &mut heap, &globals, OWNER + 0xc),
        Err(LightError::Write {
            rva: 0x4c973,
            address: ROWS + 0x10000 + 0x58
        })
    );
    assert_eq!(host.allocations.last(), Some(&(0, 0x4c957)));
    assert!(host.frees.is_empty());
}

#[test]
fn retirement_dispatch_precedes_the_row_base_read() {
    let (mut host, mut heap, _) = fixture(false);
    heap.blocks.insert(OWNER, vec![VTABLE]);
    heap.blocks.insert(OWNER + 0x10, vec![1]);
    host.replace_on_stop = true;
    assert_eq!(retire_4c750(&mut host, &mut heap, OWNER, 0), Ok(0x1234));
    assert_eq!(heap.word(MOVED + 0x50, 0), FREE);
}

#[test]
fn allocation_and_checked_boundaries_preserve_partial_state() {
    let (mut host, mut heap, mut globals) = fixture(false);
    host.fail_size = Some(0x20);
    assert_eq!(
        create_4bd40(&mut host, &mut heap, &mut globals, 0, 0, 0, None),
        Ok(0)
    );
    assert!(!heap.mapped(OWNER));

    host.fail_size = Some(20 * ROW_BYTES);
    assert_eq!(
        create_4bd40(&mut host, &mut heap, &mut globals, 0, 0, 0, None),
        Ok(OWNER)
    );
    assert_eq!(heap.word(OWNER + 0xc, 0), 0);
    assert_eq!(
        allocate_4c600(&mut host, &mut heap, &globals, OWNER, 3),
        Err(LightError::Write {
            rva: 0x4c643,
            address: 4
        })
    );
    assert_eq!(heap.word(OWNER + 0x10, 0), 1);

    let (mut host, mut heap, mut globals) = fixture(true);
    assert_eq!(
        construct_4bd70(
            &mut host,
            &mut heap,
            &mut globals,
            OWNER,
            2,
            SELECTORS,
            WORLD,
            None
        ),
        Err(LightError::MissingAlpha { rva: 0x4bf86 })
    );
    assert_eq!(heap.word(ROWS + 0x10, 0), 0x3f800000);
    assert_eq!(heap.word(ROWS + 0x14, 0), 0xbaadf00d);
    assert_eq!(heap.word(OWNER + 0x18, 0), FILL);

    let (mut host, mut heap, mut globals) = fixture(true);
    assert_eq!(
        construct_4bd70(
            &mut host,
            &mut heap,
            &mut globals,
            OWNER,
            u32::MAX,
            SELECTORS,
            WORLD,
            None
        ),
        Err(LightError::InvalidCount {
            rva: 0x4be38,
            count: u32::MAX
        })
    );
    assert_eq!(host.world_calls, 1);
    assert_eq!(heap.word(OWNER + 8, 0), TRANSFORM);
    assert_eq!(
        set_color_4c0b0(&mut heap, OWNER, u32::MAX, [0; 4]),
        Err(LightError::InvalidId {
            rva: 0x4fe60,
            caller: 0x4c0ba,
            id: u32::MAX,
            count: 0
        })
    );
}

#[test]
fn direction_resolves_the_current_fast_binding_after_the_matrix_call() {
    let (mut host, mut heap, mut globals) = fixture(true);
    construct_4bd70(
        &mut host,
        &mut heap,
        &mut globals,
        OWNER,
        1,
        SELECTORS,
        WORLD,
        Some(7),
    )
    .unwrap();
    let before = heap.blocks[&ROWS].clone();
    heap.set_word(FAST + 0x8c, 0x12345678, 0);
    let mut mxcsr = 0x1f80;
    assert_eq!(
        set_direction_4c4d0(
            &mut host,
            &mut heap,
            &mut globals,
            &mut mxcsr,
            OWNER,
            0,
            2,
            [0; 3]
        ),
        Err(LightError::MissingBinding {
            rva: 0x4c565,
            receiver: 0x12345678,
            slot: 0x8c
        })
    );
    assert_eq!(host.matrix_calls, 1);
    assert_eq!(heap.blocks[&ROWS], before);
    assert_eq!(mxcsr, 0x1f80);
}

#[test]
fn mask_uses_all_supplied_image_words() {
    let mut globals = LightGlobals {
        mask_733f8: 0xdeadbeef,
        fast_proc_640f8: FAST,
    };
    let mut image = [0; 12];
    image[0] = 0x80000000;
    image[11] = 0x40;
    sync_mask_4c9f0(&mut globals, &image);
    assert_eq!(
        globals,
        LightGlobals {
            mask_733f8: 0x80000040,
            fast_proc_640f8: FAST
        }
    );
}

#[test]
#[ignore = "requires GOG and the 32-bit terrain_light_manager oracle"]
fn light_manager_matches_original_full() {
    let root = std::path::PathBuf::from(
        std::env::var_os("FPARKAN_GOG_ROOT")
            .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into()),
    );
    let exe = std::env::var_os("FPARKAN_TERRAIN_LIGHT_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/terrain_light_manager.exe")
        });
    let output = std::process::Command::new(exe)
        .arg(root.join("AniMesh.dll"))
        .output()
        .expect("launch Terrain light oracle");
    assert!(
        output.status.success(),
        "Terrain light oracle: {:?} {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let native: Vec<_> = text.lines().collect();
    let expected = scenario();
    assert_eq!(native.len(), expected.len());
    for ((tag, words), line) in expected.into_iter().zip(native) {
        let mut fields = line.split_whitespace();
        assert_eq!(fields.next(), Some(tag));
        let got: Vec<_> = fields
            .map(|s| u32::from_str_radix(s, 16).unwrap())
            .collect();
        if words != got {
            let first = words
                .iter()
                .zip(&got)
                .position(|(a, b)| a != b)
                .unwrap_or(words.len().min(got.len()));
            panic!(
                "{tag} first differing word {first}: Rust {:?}, native {:?}; lengths {} / {}",
                words.get(first),
                got.get(first),
                words.len(),
                got.len()
            );
        }
    }
}
