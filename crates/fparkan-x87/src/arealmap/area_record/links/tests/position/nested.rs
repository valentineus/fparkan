//! Nested current-area fixtures for the 0x23240 position oracle.

use super::*;

const RESULT_WORDS: usize = 90 + 640 * 5 + 257;

fn polygon(shape: u32, target: bool, index: u32) -> Vec<u32> {
    if !target && shape == 5 {
        return vec![];
    }
    let points: Vec<[f32; 2]> = if !target && shape == 2 {
        vec![
            [0., 0.],
            [10., 0.],
            [10., 10.],
            [7., 10.],
            [7., 3.],
            [3., 3.],
            [3., 10.],
            [0., 10.],
        ]
    } else if target {
        let x = if index == 0 {
            match shape {
                1 => 13.,
                3 => 11.999,
                4 => 12.,
                _ => 10.,
            }
        } else {
            10.
        };
        if shape == 7 {
            vec![[x, 0.], [x, 10.], [20., 10.], [20., 0.]]
        } else {
            vec![[x, 0.], [20., 0.], [20., 10.], [x, 10.]]
        }
    } else {
        vec![[0., 0.], [10., 0.], [10., 10.], [0., 10.]]
    };
    points
        .into_iter()
        .flat_map(|[x, y]| [x.to_bits(), y.to_bits(), 0])
        .collect()
}

fn setup(request: [u32; 56]) -> (Heap, X87Stack, PositionHost) {
    assert!(
        request[1] <= 2 && request[3] <= 2 && request[5] <= 2 && request[6] <= 7 && request[7] <= 2
    );
    let mut heap = Heap::default();
    heap.blocks.insert(SYSTEM, vec![0; 0x1cc / 4]);
    heap.blocks.insert(ROWS, vec![0; 2 * 0x78 / 4]);
    heap.blocks.insert(SCRATCH, vec![0; 4]);
    heap.blocks.insert(QUEUE, vec![0]);
    heap.blocks.insert(CALL.exception, vec![0; 66]);
    heap.blocks
        .insert(IMAGE + 0x3d0c0, vec![0x11223344, 0x55667788]);
    heap.blocks.insert(IMAGE + 0x3ffcc, vec![request[48]]);
    heap.blocks.insert(IMAGE + 0x42fc8, vec![0]);
    heap.blocks.insert(DESC, vec![1 << 22]);
    heap.blocks.insert(LIST, vec![0]);
    heap.blocks.insert(LINKS, vec![u32::MAX, u32::MAX, 1, 0]);
    heap.blocks.insert(OVERLAP, vec![0; 5]);
    heap.blocks.insert(
        OVERLAP + 0x100,
        if request[6] == 7 {
            vec![0, 1]
        } else {
            vec![0x0003_0000, 0x0003_0001]
        },
    );
    for (offset, value) in [
        (0, IMAGE + 0x39810),
        (0x28, 2),
        (0x30, ROWS),
        (0x1a4, 20f32.to_bits()),
        (0x1a8, 20f32.to_bits()),
        (0x1b0, 0.05f32.to_bits()),
        (0x1b4, 0.05f32.to_bits()),
        (0x1bc, 1),
        (0x1c0, 1),
        (0x1c4, DESC),
        (0x1c8, LIST),
    ] {
        heap.set_word(SYSTEM + offset, value, 0);
    }
    heap.set_word(OVERLAP + 4, request[5], 0);
    heap.set_word(OVERLAP + 0xc, OVERLAP + 0x100, 0);
    heap.blocks.insert(
        0xb0000,
        (0..8)
            .map(|i| {
                if i == 1 || request[6] == 6 {
                    1
                } else {
                    u32::MAX
                }
            })
            .collect(),
    );
    for i in 0..2u32 {
        let row = ROWS + i * 0x78;
        let raw = RAW + i * 0x100;
        let owner = OWNERS + i * 0x100;
        let children = if i == 0 { FIRST } else { SECOND };
        construct_system_area_29900(&mut heap, row, IMAGE);
        heap.blocks.insert(raw, vec![0; 9]);
        heap.set_word(raw + 0x20, if i == 0 { request[2] } else { request[4] }, 0);
        heap.blocks.insert(owner, vec![0; 0x80 / 4]);
        heap.blocks.insert(children, vec![0; 2 * 0xa0 / 4]);
        for (offset, value) in [
            (0x34, if i == 0 { request[1] } else { request[5] }),
            (0x3c, children),
            (0x78, OVERLAP),
        ] {
            heap.set_word(owner + offset, value, 0);
        }
        for j in 0..2u32 {
            let child = children + j * 0xa0;
            let vertices = POLYGONS + i * 0x1000 + j * 0x100;
            let points = polygon(request[6], i != 0, j);
            let count = points.len() as u32 / 3;
            if !points.is_empty() {
                heap.blocks.insert(vertices, points);
            }
            for (offset, value) in [
                (4, if i == 0 { 5f32 } else { 15f32 }.to_bits()),
                (8, 5f32.to_bits()),
                (0x10, count),
                (0x14, if count == 0 { 0x1111_1111 } else { vertices }),
                (0x18, 0x2222_2222),
                (0x54, count),
                (0x5c, vertices),
                (0x68, count),
                (0x70, 0xb0000),
                (0x78, IMAGE + 0x39290),
                (0x8c, IMAGE + 0x392a8),
            ] {
                heap.set_word(child + offset, value, 0);
            }
        }
        for (offset, value) in [
            (4, raw),
            (8, polygon(request[6], i != 0, 0).len() as u32 / 3),
            (0xc, POLYGONS + i * 0x1000),
            (0x10, LINKS),
            (0x4c, if i == 0 || request[3] == 1 { owner } else { 0 }),
        ] {
            heap.set_word(row + offset, value, 0);
        }
    }
    if request[3] == 2 {
        heap.set_word(LINKS + 12, u32::MAX, 0);
    }
    heap.blocks.insert(
        OBJECTS,
        (0..4u32)
            .map(|i| {
                if request[8 + i as usize * 12] & 1 != 0 {
                    OBJECT_BASE + i * 0x100
                } else {
                    0
                }
            })
            .collect(),
    );
    heap.blocks
        .insert(ITEM_BASE, (0..4u32).flat_map(|_| 0..3u32).collect());
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(1.5f32.to_bits());
    (
        heap,
        stack,
        PositionHost {
            request,
            events: vec![],
            next: 0x3000_0000,
        },
    )
}

pub(super) fn result(packet: &mut [u8]) -> u32 {
    let request = std::array::from_fn(|i| word(packet, i * 4));
    let (mut heap, mut stack, mut host) = setup(request);
    let result =
        link_system_area_23240(&mut heap, &mut stack, SYSTEM, 0, SCRATCH, CALL, &mut host).unwrap();
    let mut out = [0u32; RESULT_WORDS];
    out[2] = result;
    let offsets = [
        0x28, 0x2c, 0x30, 0x34, 0x38, 0x3c, 0x40, 0x44, 0x54, 0x58, 0x5c,
    ];
    for (i, offset) in offsets.into_iter().enumerate() {
        let value = heap.word(ROWS + offset, 0);
        out[11 + i] = if matches!(offset, 0x44 | 0x5c) {
            u32::from(value != 0)
        } else {
            value
        };
    }
    out[3] = heap.word(IMAGE + 0x3d0c0, 0);
    out[4] = heap.word(IMAGE + 0x3d0c4, 0);
    out[5] = u32::from(stack.status);
    out[6] = u32::from(stack.tags);
    for (i, bytes) in stack.st[0].chunks(4).enumerate() {
        let mut word = [0; 4];
        word[..bytes.len()].copy_from_slice(bytes);
        out[7 + i] = u32::from_le_bytes(word);
    }
    out[40] = 0x007f;
    let mut registers = [0; 80];
    for (dest, register) in registers.chunks_exact_mut(10).zip(stack.st) {
        dest.copy_from_slice(&register);
    }
    for (dest, bytes) in out[41..61].iter_mut().zip(registers.chunks_exact(4)) {
        *dest = u32::from_le_bytes(bytes.try_into().unwrap());
    }
    out[10] = host.events.len() as u32;
    assert!(host.events.len() <= 640);
    for (i, event) in host.events.into_iter().enumerate() {
        out[90 + i * 5..95 + i * 5].copy_from_slice(&event);
    }
    out[3290] = heap.word(IMAGE + 0x3ffcc, 0);
    let offsets = [
        0x40, 0x44, 0x48, 0x4c, 0x10, 0x14, 4, 8, 12, 0x30, 0x34, 0x38, 0x3c, 0x54, 0x7c, 0x80,
        0x84, 0x90, 0x94, 0x98,
    ];
    for j in 0..2u32 {
        let child = FIRST + j * 0xa0;
        let base = 3291 + j as usize * 128;
        let pointer = |value| {
            if value == 0 {
                0
            } else if value == heap.word(child + 0x5c, 0) {
                1
            } else if value == heap.word(child + 0x84, 0) {
                2
            } else if value == heap.word(child + 0x98, 0) {
                3
            } else {
                4
            }
        };
        for (i, offset) in offsets.into_iter().enumerate() {
            let value = heap.word(child + offset, 0);
            out[base + i] = if matches!(offset, 0x4c | 0x14) {
                pointer(value)
            } else if matches!(offset, 0x84 | 0x98) {
                u32::from(value != 0)
            } else {
                value
            };
        }
        out[base + 100] = pointer(heap.word(child + 0x18, 0));
        let pairs = heap.word(child + 0x7c, 0);
        let records = heap.word(child + 0x90, 0);
        assert!(pairs <= 8 && records <= 16);
        for i in 0..pairs * 2 {
            let address = heap.word(child + 0x84, 0) + i * 4;
            out[base + 20 + i as usize] = heap.word(address, 0);
        }
        for i in 0..records * 4 {
            let address = heap.word(child + 0x98, 0) + i * 4;
            out[base + 36 + i as usize] = heap.word(address, 0);
        }
    }
    for (dest, value) in packet[REQUEST..].chunks_exact_mut(4).zip(out) {
        dest.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn request(shape: u32, mode: u32, children: u32, targets: u32) -> [u32; 56] {
    let mut input = [0; 56];
    input[..8].copy_from_slice(&[3, children, 1, mode, 1, targets, shape, 0]);
    input[48] = 1;
    input
}

fn linked_objects_request() -> [u32; 56] {
    let mut input = request(0, 2, 1, 0);
    input[7] = 2;
    input[8..11].copy_from_slice(&[7, 42, 3]);
    input[11..20].copy_from_slice(&[
        5f32.to_bits(),
        5f32.to_bits(),
        1,
        5f32.to_bits(),
        5f32.to_bits(),
        0,
        15f32.to_bits(),
        5f32.to_bits(),
        1,
    ]);
    input[20..23].copy_from_slice(&[7, 43, 1]);
    input[23..26].copy_from_slice(&[2f32.to_bits(), 2f32.to_bits(), 1]);
    input
}

fn requests() -> Vec<[u32; 56]> {
    let mut cases = Vec::new();
    for shape in 0..=6 {
        for mode in 0..=2 {
            for targets in 0..=2 {
                cases.push(request(shape, mode, 2, targets));
            }
        }
    }
    let mut inactive = request(0, 1, 2, 2);
    inactive[2] = 0;
    cases.push(inactive);
    let mut inactive_neighbor = request(0, 1, 1, 1);
    inactive_neighbor[4] = 0;
    cases.push(inactive_neighbor);
    // Preserve both inputs that exposed the reversed-edge comparison.
    cases.push(request(7, 1, 2, 1));
    let mut property_failure = request(7, 1, 1, 1);
    property_failure[48] = 0;
    property_failure[9] = u32::MAX;
    property_failure[21] = u32::MAX;
    cases.push(property_failure);
    cases.push(linked_objects_request());
    cases
}

#[test]
fn nested_links_and_centers_preserve_expected_fields() {
    for (shape, mode, expected) in [
        (0, 0, 0xffff_fff1),
        (0, 1, 0x0000_fff2),
        (1, 1, 0),
        (3, 1, 0x0000_fff2),
        (4, 1, 0),
        (7, 1, 0),
        (0, 2, 0),
    ] {
        let mut packet = packet(request(shape, mode, 1, 1));
        result(&mut packet);
        let count = word(&packet, REQUEST + (3291 + 2) * 4);
        assert_eq!(
            count,
            u32::from(expected != 0),
            "shape {shape}, mode {mode}"
        );
        if count != 0 {
            assert_eq!(word(&packet, REQUEST + (3291 + 36) * 4), expected);
        }
    }
    for shape in [2, 5] {
        let mut packet = packet(request(shape, 2, 1, 0));
        result(&mut packet);
        assert_ne!(word(&packet, REQUEST + 3290 * 4), 1, "shape {shape}");
    }
    let mut linked = packet(linked_objects_request());
    result(&mut linked);
    let base = REQUEST + 3291 * 4;
    assert_eq!(word(&linked, base + 17 * 4), 2);
    assert_eq!(word(&linked, base + 36 * 4), 0x0000_fff3);
    assert_eq!(word(&linked, base + 37 * 4), 42);
    assert_eq!(word(&linked, base + 40 * 4), 0x0000_fff3);
    assert_eq!(word(&linked, base + 41 * 4), 43);
    let mut inactive = request(0, 1, 1, 1);
    inactive[2] = 0;
    let mut packet = packet(inactive);
    result(&mut packet);
    assert_eq!(word(&packet, REQUEST + 2 * 4), IMAGE + 0x43420);
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 position oracle"]
fn nested_links_match_original() {
    let inputs: Vec<_> = requests().into_iter().map(packet).collect();
    let original = oracle::standalone_results(command(), REQUEST, RESPONSE, &inputs);
    for (index, (input, (_, expected))) in inputs.iter().zip(original).enumerate() {
        let mut actual = input.clone();
        result(&mut actual);
        if let Some(offset) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "nested {index}, offset {offset:#x}, original {:02x}, Rust {:02x}",
                expected[offset], actual[offset]
            );
        }
    }
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 position oracle"]
fn nested_links_match_original_property() {
    let object = (
        0u32..8,
        prop_oneof![Just(u32::MAX), any::<u32>()],
        0u32..=3,
        0u32..=20,
        0u32..=20,
        any::<bool>(),
    );
    property::compare(
        "ArealMap.dll RVA 0x23240 nested current area",
        property::seed(0x2372c),
        256,
        (
            0u32..=6,
            0u32..=2,
            0u32..=2,
            0u32..=2,
            any::<bool>(),
            any::<bool>(),
            any::<u32>(),
            0u32..=2,
            proptest::collection::vec(object, 2),
        ),
        |(shape, mode, children, targets, active, neighbor_active, seed, count, objects)| {
            let mut input = request(shape, mode, children, targets);
            input[2] = u32::from(active);
            input[4] = u32::from(neighbor_active);
            input[7] = count;
            input[48] = seed;
            for (i, (flags, id, n, x, y, enabled)) in objects.into_iter().enumerate() {
                let base = 8 + i * 12;
                input[base..base + 3].copy_from_slice(&[flags, id, n]);
                for item in 0..3 {
                    input[base + 3 + item * 3..base + 6 + item * 3].copy_from_slice(&[
                        (x as f32).to_bits(),
                        (y as f32).to_bits(),
                        u32::from(enabled),
                    ]);
                }
            }
            packet(input)
        },
        |inputs| oracle::standalone_results(command(), REQUEST, RESPONSE, inputs),
        rust_result,
    );
}
