use super::*;

const MAX_ROWS: usize = 12;
const MAX_STEPS: usize = 4;
const WIRE_ROW: usize = 0x88;
const REQUEST: usize = 20 + (MAX_ROWS + MAX_STEPS) * WIRE_ROW;
const RESIZE_REQUEST: usize = REQUEST + MAX_STEPS * 4;
const STEP: usize = 28 + MAX_ROWS * WIRE_ROW;
const RESPONSE: usize = MAX_STEPS * STEP;

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn fixed_request(kind: u32, count: u32, capacity: u32) -> Vec<u8> {
    let mut packet = vec![0; REQUEST + RESPONSE];
    for (i, value) in [kind, 0x7acf_1983, count, capacity, 4]
        .into_iter()
        .enumerate()
    {
        put(&mut packet, i * 4, value);
    }
    for i in 0..MAX_ROWS + MAX_STEPS {
        let base = if i < MAX_ROWS {
            i + 1
        } else {
            i - MAX_ROWS + 20
        };
        for byte in 0..WIRE_ROW {
            packet[20 + i * WIRE_ROW + byte] = (base * 55 + byte * 17) as u8;
        }
    }
    packet
}

fn run_packet_for<const N: usize>(packet: &mut [u8], layout: Layout) {
    let marker = word(packet, 4);
    let count = word(packet, 8);
    let capacity = word(packet, 12) as usize;
    let steps = word(packet, 16) as usize;
    assert!(capacity <= MAX_ROWS && steps <= MAX_STEPS);
    let read_row = |i: usize| -> [u8; N] {
        let offset = 20 + i * WIRE_ROW;
        packet[offset..offset + N].try_into().unwrap()
    };
    let rows = (0..capacity).map(read_row).collect();
    let sources: Vec<_> = (0..steps).map(|i| read_row(MAX_ROWS + i)).collect();
    let mut queue = DetachedQueue::from_slots(marker, count, rows).unwrap();
    for (i, source) in sources.iter().enumerate() {
        let old_address = if queue.rows.is_empty() {
            std::ptr::null()
        } else {
            queue.rows.as_ptr()
        };
        let index = append(&mut queue, source, layout, allocate).unwrap();
        let address = if queue.rows.is_empty() {
            std::ptr::null()
        } else {
            queue.rows.as_ptr()
        };
        let known = queue
            .rows
            .iter()
            .take_while(|row| row.fully_initialized)
            .count() as u32;
        write_step(
            &mut packet[REQUEST + i * STEP..][..STEP],
            &queue,
            layout,
            index,
            address != old_address,
            known,
        );
    }
}

fn write_step<const N: usize>(
    out: &mut [u8],
    queue: &DetachedQueue<N>,
    layout: Layout,
    index: u32,
    moved: bool,
    known: u32,
) {
    for (j, value) in [
        index,
        queue.marker(),
        queue.count(),
        queue.capacity(),
        u32::from(moved),
        known,
        1,
    ]
    .into_iter()
    .enumerate()
    {
        put(out, j * 4, value);
    }
    for (index, row) in queue.rows.iter().enumerate() {
        for byte in 0..N {
            if row.fully_initialized || layout.writes(byte) {
                out[28 + index * WIRE_ROW + byte] = row.bytes[byte];
            }
        }
    }
}

fn run_packet(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    match word(packet, 0) {
        0 => run_packet_for::<0x88>(packet, Layout::Motion),
        1 => run_packet_for::<0x48>(packet, Layout::Damage),
        _ => panic!("invalid queue kind"),
    }
    0
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
    })
}

// Each tuple is the native index, count, capacity, pointer change, and number
// of fully known slots. The six snapshots use the same three queue shapes.
const GOG_SHAPES: [[(u32, u32, u32, u32, u32); MAX_STEPS]; 3] = [
    [
        (0, 1, 2, 1, 1),
        (1, 2, 3, 1, 2),
        (2, 3, 4, 1, 3),
        (3, 4, 5, 1, 4),
    ],
    [
        (1, 2, 3, 0, 3),
        (2, 3, 4, 1, 3),
        (3, 4, 5, 1, 4),
        (4, 5, 6, 1, 5),
    ],
    [
        (2, 3, 4, 1, 3),
        (3, 4, 5, 1, 4),
        (4, 5, 6, 1, 5),
        (5, 6, 7, 1, 6),
    ],
];

fn fixed_gog_response(packet: &[u8], kind: u32, shape: usize) -> Vec<u8> {
    let mut result = vec![0; RESPONSE];
    let stride = if kind == 0 { 0x88 } else { 0x48 };
    let mut spare = [0; WIRE_ROW];
    if kind == 0 {
        spare[0x64..0x68].fill(0xff);
        spare[0x68] = 1;
    } else {
        spare[0x08..0x0c].copy_from_slice(&0xffff_fffe_u32.to_le_bytes());
        spare[0x10..0x14].copy_from_slice(&0xffff_fffe_u32.to_le_bytes());
        spare[0x14..0x18].fill(0xff);
        spare[0x44..0x48].fill(0xff);
    }
    let first = word(packet, 8) as usize;
    for (step, &(index, count, capacity, moved, complete)) in GOG_SHAPES[shape].iter().enumerate() {
        let at = step * STEP;
        for (i, value) in [index, 0x7acf_1983, count, capacity, moved, complete, 1]
            .into_iter()
            .enumerate()
        {
            put(&mut result, at + i * 4, value);
        }
        for row in 0..capacity as usize {
            let dst = at + 28 + row * WIRE_ROW;
            let input_row = if row < first {
                Some(row)
            } else if row <= index as usize {
                Some(MAX_ROWS + row - first)
            } else if moved == 0 {
                Some(row)
            } else {
                None
            };
            let bytes = if let Some(input_row) = input_row {
                let src = 20 + input_row * WIRE_ROW;
                &packet[src..src + stride]
            } else {
                &spare[..stride]
            };
            result[dst..dst + stride].copy_from_slice(bytes);
        }
    }
    result
}

#[test]
fn fixed_gog_snapshots() {
    // FNV-1a of all four normalized native snapshots, including each active
    // and defined spare byte, source preservation and pointer-change flag.
    let cases = [
        (0, 0, 0, 0xd752_5923_4f41_f1dd),
        (0, 1, 3, 0xb854_252b_c49b_4b30),
        (0, 2, 3, 0x0fe5_a943_b5b1_9ee5),
        (1, 0, 0, 0xf431_4e0b_f267_d785),
        (1, 1, 3, 0xc2ec_7c27_ab89_7295),
        (1, 2, 3, 0x4c9c_ad79_0cb9_6abd),
    ];
    for (case, (kind, count, cap, expected)) in cases.into_iter().enumerate() {
        let mut packet = fixed_request(kind, count, cap);
        let native = fixed_gog_response(&packet, kind, case % 3);
        assert_eq!(fnv1a(&native), expected, "native snapshot {case}");
        assert_eq!(run_packet(&mut packet), 0);
        assert_eq!(
            packet[REQUEST..],
            native,
            "kind {kind} count {count} cap {cap}"
        );
        for step in 0..MAX_STEPS {
            let at = REQUEST + step * STEP;
            assert_eq!(word(&packet, at), count + step as u32);
            assert_eq!(word(&packet, at + 4), 0x7acf_1983);
            assert_eq!(word(&packet, at + 24), 1);
        }
    }
}

#[test]
fn failed_growth_falls_through_and_preserves_the_published_count() {
    fn check<const N: usize>(layout: Layout) {
        let source = [0x91; N];
        let mut queue = DetachedQueue::from_slots(7, 2, vec![[0x23; N]; 3]).unwrap();
        let address = queue.rows.as_ptr();
        assert_eq!(append(&mut queue, &source, layout, |_| None), Ok(2));
        assert_eq!(queue.count(), 3);
        assert_eq!(queue.capacity(), 3);
        assert_eq!(queue.rows.as_ptr(), address);
        assert_eq!(queue.active_row_mut(2).map(|row| *row), Some(source));
        assert_eq!(
            append(&mut queue, &source, layout, |_| None),
            Err(QueueError::UnbackedDestination {
                rva: layout.rva(),
                index: 3
            })
        );
        assert_eq!(queue.count(), 4);
        assert_eq!(queue.capacity(), 3);
        assert!(matches!(
            queue.active_rows(),
            Err(QueueError::InvalidCount {
                rva,
                count: 4,
                capacity: 3
            }) if rva == layout.rva()
        ));
    }
    check::<0x88>(Layout::Motion);
    check::<0x48>(Layout::Damage);
}

#[test]
fn fresh_slots_expose_only_native_writes() {
    let mut motion = DetachedQueue::<0x88>::new(9);
    assert_eq!(append_11b50(&mut motion, &[0x77; 0x88]), Ok(0));
    assert!(motion.rows[0].fully_initialized);
    assert!(!motion.rows[1].fully_initialized);
    assert_eq!(motion.rows[1].bytes[0x64..0x68], [0xff; 4]);
    assert_eq!(motion.rows[1].bytes[0x68], 1);
    for offset in 0..0x88 {
        assert_eq!(
            Layout::Motion.writes(offset),
            !(0x24..0x64).contains(&offset) && !(0x69..0x6c).contains(&offset)
        );
    }
    let mut damage = DetachedQueue::<0x48>::new(3);
    assert_eq!(append_11c60(&mut damage, &[0x88; 0x48]), Ok(0));
    assert_eq!(damage.rows[1].bytes[0x44..], [0xff; 4]);
    for offset in 0..0x48 {
        assert_eq!(
            Layout::Damage.writes(offset),
            !(0x18..0x1c).contains(&offset)
        );
    }
    assert_eq!(motion.active_rows().unwrap().count(), 1);
    assert_eq!(damage.active_rows().unwrap().count(), 1);
}

fn oracle_command() -> std::process::Command {
    let exe = std::env::var_os("FPARKAN_CONTROL_DETACHED_ORACLE").expect("oracle executable");
    let dll = std::env::var_os("FPARKAN_CONTROL_DLL").expect("Control.dll path");
    let mut command = std::process::Command::new(exe);
    command.arg(dll);
    command
}

#[test]
#[ignore = "requires the SHA-checked x86 control_detached_queue oracle and GOG Control.dll"]
fn resize_and_append_match_native() {
    const APPEND: u32 = u32::MAX;
    let scenarios: [(u32, u32, &[u32]); 9] = [
        (0, 0, &[0]),
        (2, 3, &[0]),
        (2, 3, &[1]),
        (2, 3, &[2]),
        (3, 3, &[3]),
        (2, 3, &[4]),
        (4, 6, &[5]),
        (2, 3, &[4, APPEND, 1, APPEND]),
        (0, 0, &[APPEND, 3, APPEND, 2]),
    ];
    let inputs: Vec<_> = scenarios
        .iter()
        .map(|&(count, cap, actions)| {
            let mut packet = fixed_request(0, count, cap);
            packet.resize(RESIZE_REQUEST + RESPONSE, 0);
            put(&mut packet, 16, actions.len() as u32);
            for (i, action) in actions.iter().copied().enumerate() {
                put(&mut packet, REQUEST + i * 4, action);
            }
            packet
        })
        .collect();
    let mut command = oracle_command();
    command.arg("--resize-vectors");
    let results = crate::oracle::standalone_results(command, RESIZE_REQUEST, RESPONSE, &inputs);
    for ((&(_, cap, actions), input), (_, expected)) in scenarios.iter().zip(&inputs).zip(results) {
        let row = |i: usize| {
            let at = 20 + i * WIRE_ROW;
            input[at..at + WIRE_ROW].try_into().unwrap()
        };
        let rows = (0..cap as usize).map(row).collect();
        let mut queue = DetachedQueue::from_slots(word(input, 4), word(input, 8), rows).unwrap();
        let mut actual = input.clone();
        for (i, &action) in actions.iter().enumerate() {
            let before = if queue.rows.is_empty() {
                std::ptr::null()
            } else {
                queue.rows.as_ptr()
            };
            let index = if action == APPEND {
                append_11b50(&mut queue, &row(MAX_ROWS + i)).unwrap()
            } else {
                super::resize::resize_11dd0(&mut queue, action).unwrap();
                APPEND
            };
            let after = if queue.rows.is_empty() {
                std::ptr::null()
            } else {
                queue.rows.as_ptr()
            };
            let initialized = queue.rows.iter().enumerate().fold(0, |mask, (n, row)| {
                mask | (u32::from(row.fully_initialized) << n)
            });
            let at = RESIZE_REQUEST + i * STEP;
            write_step(
                &mut actual[at..at + STEP],
                &queue,
                Layout::Motion,
                index,
                before != after,
                initialized,
            );
        }
        assert_eq!(actual, expected, "capacity {cap}, actions {actions:?}");
    }
}

fn generated_request(
    kind: u32,
    capacity: u32,
    count: u32,
    steps: u32,
    seed: u32,
    marker: u32,
) -> Vec<u8> {
    let mut packet = fixed_request(kind, count, capacity);
    put(&mut packet, 4, marker);
    put(&mut packet, 16, steps);
    let mut state = seed;
    for byte in &mut packet[20..REQUEST] {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *byte = (state >> 24) as u8;
    }
    packet
}

#[test]
#[ignore = "requires the SHA-checked x86 control_detached_queue oracle and GOG Control.dll"]
fn generated_matches_native() {
    use proptest::prelude::*;

    for (kind, rva) in [(0, 0x11b50_u32), (1, 0x11c60_u32)] {
        let cases = (0_u32..=7).prop_flat_map(|capacity| {
            (
                Just(capacity),
                0_u32..=capacity,
                0_u32..=4,
                any::<u32>(),
                any::<u32>(),
            )
        });
        crate::property::compare(
            &format!("Control.dll RVA {rva:#x}"),
            crate::property::seed(u64::from(rva)),
            1024,
            cases,
            |(cap, count, steps, seed, marker)| {
                generated_request(kind, cap, count, steps, seed, marker)
            },
            |inputs| crate::oracle::standalone_results(oracle_command(), REQUEST, RESPONSE, inputs),
            run_packet,
        );
    }
}

#[test]
#[ignore = "requires the SHA-checked x86 control_detached_queue oracle and GOG Control.dll"]
fn fixed_matches_native() {
    let inputs: Vec<_> = [0, 1]
        .into_iter()
        .flat_map(|kind| {
            [(0, 0), (1, 3), (2, 3)].map(|(count, cap)| fixed_request(kind, count, cap))
        })
        .collect();
    let results = crate::oracle::standalone_results(oracle_command(), REQUEST, RESPONSE, &inputs);
    assert_eq!(results.len(), 6);
    for (mut actual, (_, expected)) in inputs.into_iter().zip(results) {
        assert_eq!(run_packet(&mut actual), 0);
        assert_eq!(actual, expected);
    }
}
