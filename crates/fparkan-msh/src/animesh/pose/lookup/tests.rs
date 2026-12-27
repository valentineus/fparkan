use super::*;

const IMAGE: u32 = 0x10000000;
const MESH: u32 = 0x1000;
const NODES: u32 = 0x5000;
const OWNER: u32 = 0x2000;
const STREAM: u32 = 0x3000;
const RECORDS: u32 = 0x4000;
const LIST: u32 = 0x7000;
const PAIR: u32 = 0x8000;
const CASES: [(u32, u32); 11] = [
    (0, 0),
    (1, 0x10),
    (2, 4),
    (3, 0x1c),
    (1, 8),
    (0, 4),
    (2, 0x14),
    (4, 0x1c),
    (u32::MAX, 0),
    (3, 0x10),
    (0, 0x10000000),
];

fn fixture() -> Heap {
    let mut h = Heap::default();
    for (base, words) in [
        (MESH, 0x220 / 4),
        (NODES, 4 * 0x130 / 4),
        (OWNER, 9),
        (STREAM, 64),
        (RECORDS, 3 * 0x44 / 4),
        (LIST, 16),
        (PAIR, 2),
        (IMAGE + 0x25bc8, 13),
    ] {
        h.blocks.insert(base, vec![0; words]);
    }
    for i in 0..13 {
        h.set_word(IMAGE + 0x25bc8 + 4 * i, 0xa5a5a5a5, 0);
    }
    for i in 0..64 {
        h.set_word(STREAM + 4 * i, u32::MAX, 0);
    }
    for (at, value) in [(0, 0), (4, 1), (10, 2), (17, 0)] {
        for (i, b) in value_u32(value).into_iter().enumerate() {
            h.set_byte(LIST + at + i as u32, b, 0);
        }
    }
    for (at, b) in [(8, 0x7a), (9, 0x22), (14, 0x55), (15, 0x33), (16, 0)] {
        h.set_byte(LIST + at, b, 0);
    }
    for (at, value) in [
        (OWNER, STREAM),
        (OWNER + 8, RECORDS),
        (OWNER + 0x20, LIST),
        (MESH + 0x1a8, NODES),
        (MESH + 0x1ac, 4),
        (MESH + 0x158, 0x3fc00000),
        (MESH + 0x15c, 0x40000000),
        (MESH + 0x160, 0x3f000000),
    ] {
        h.set_word(at, value, 0);
    }
    for n in 0..4 {
        let node = NODES + n * 0x130;
        for (at, value) in [
            (0, 0x1010 + n),
            (8, n),
            (0x14, 0x2020 + n),
            (0x18, 0x3030 + n),
            (0x1c, if n == 2 { 1 } else { n % 3 }),
            (0x114, 0x4040 + n),
            (0x12c, OWNER),
        ] {
            h.set_word(node + at, value, 0);
        }
        for state in 0..3 {
            let offset = 8 + 2 * (state * 5 + n * 19);
            let value: u16 = if n == 2 && state == 1 {
                u16::MAX
            } else {
                ((n + state) % 3) as u16
            };
            for (i, b) in value.to_le_bytes().into_iter().enumerate() {
                h.set_byte(STREAM + offset + i as u32, b, 0);
            }
        }
    }
    for i in 0..3 {
        h.set_word(RECORDS + i * 0x44 + 0x30, 0x3fa00000 + i * 0x00800000, 0);
        h.set_word(RECORDS + i * 0x44 + 0x34, 0xc0200000 + i * 0x00800000, 0);
    }
    h
}
fn value_u32(v: u32) -> [u8; 4] {
    v.to_le_bytes()
}

fn lines() -> Vec<String> {
    let mut h = fixture();
    let mut lines = Vec::new();
    for n in 0..4 {
        lines.push(format!(
            "L {n} {:08x}",
            node_payload_12530(&h, NODES + n * 0x130)
        ));
    }
    for (c, (index, mode)) in CASES.into_iter().enumerate() {
        h.set_word(PAIR + 4, index, 0);
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0x3fc00000);
        let eax = node_lookup_5b40(&mut h, &mut stack, MESH, PAIR, mode, IMAGE, |_, _, mesh| {
            assert_eq!(mesh, MESH);
            Ok(())
        })
        .unwrap();
        lines.push(format_result("C", c as u32, eax, &h, &stack));
    }
    lines
}

fn format_result(kind: &str, case: u32, eax: u32, heap: &Heap, stack: &X87Stack) -> String {
    let mut line = format!("{kind} {case} {eax:08x}");
    for i in 0..13 {
        line.push_str(&format!(" {:08x}", heap.word(IMAGE + 0x25bc8 + 4 * i, 0)));
    }
    line.push_str(&format!(" 007f {:04x} {:04x} ", stack.status, stack.tags));
    for b in stack.st.iter().flatten() {
        line.push_str(&format!("{b:02x}"));
    }
    line
}

const FLOAT_BITS: [u32; 12] = [
    0, 0x80000000, 1, 0x80000001, 0x3f800000, 0xbf800000, 0x7f800000, 0xff800000, 0x7fc12345,
    0x7f812345, 0x7f7fffff, 0x00800000,
];

fn generated_lines() -> Vec<String> {
    let mut lines = Vec::new();
    for variant in 0..12_u32 {
        for mode in 0..32_u32 {
            let mut h = fixture();
            let index = (variant + mode) % 6;
            h.set_word(PAIR + 4, index, 0);
            for i in 0..13 {
                h.set_word(IMAGE + 0x25bc8 + 4 * i, 0xa5a5a5a5, 0);
            }
            for (offset, bits) in [
                (0x158, FLOAT_BITS[variant as usize]),
                (0x15c, FLOAT_BITS[((variant + 3) % 12) as usize]),
                (0x160, FLOAT_BITS[((variant + 7) % 12) as usize]),
            ] {
                h.set_word(MESH + offset, bits, 0);
            }
            for i in 0..64 {
                h.set_word(STREAM + 4 * i, u32::MAX, 0);
            }
            for i in 0..16 {
                h.set_word(LIST + 4 * i, 0xcdcdcdcd, 0);
            }
            let mut cursor = 0;
            for n in 0..4_u32 {
                let node = NODES + n * 0x130;
                h.set_word(node + 8, n, 0);
                h.set_word(node + 0x1c, (n + variant) % 3, 0);
                for state in 0..3_u32 {
                    let slot = if state < variant % 4 {
                        ((n + state) % 3) as u16
                    } else {
                        u16::MAX
                    };
                    for (i, b) in slot.to_le_bytes().into_iter().enumerate() {
                        h.set_byte(STREAM + 8 + 2 * (state * 5 + n * 19) + i as u32, b, 0);
                    }
                }
                let len = (variant + n * 3) % 4;
                for (i, b) in len.to_le_bytes().into_iter().enumerate() {
                    h.set_byte(LIST + cursor + i as u32, b, 0);
                }
                cursor += 4;
                if len != 0 {
                    for k in 0..=len {
                        h.set_byte(LIST + cursor + k, (0x40 + n * 8 + k) as u8, 0);
                    }
                    cursor += len + 1;
                }
            }
            for i in 0..4 {
                h.set_byte(LIST + cursor + i, 0, 0);
            }
            for i in 0..3_u32 {
                h.set_word(
                    RECORDS + i * 0x44 + 0x30,
                    FLOAT_BITS[((variant + i * 3) % 12) as usize],
                    0,
                );
                h.set_word(
                    RECORDS + i * 0x44 + 0x34,
                    FLOAT_BITS[((variant + i * 5 + 1) % 12) as usize],
                    0,
                );
            }
            let mut stack = X87Stack::EMPTY;
            stack.fld_m32(0x3fc00000);
            let mut calls = 0;
            let eax = node_lookup_5b40(
                &mut h,
                &mut stack,
                MESH,
                PAIR,
                mode,
                IMAGE,
                |heap, _, mesh| {
                    assert_eq!(mesh, MESH);
                    assert!(index < 4);
                    for offset in [0x24, 0x28, 0x2c] {
                        assert_eq!(heap.word(IMAGE + 0x25bc8 + offset, 0), 0xa5a5a5a5);
                    }
                    calls += 1;
                    let ordinal = NODES + index * 0x130 + 8;
                    let old = heap.word(ordinal, 0);
                    heap.set_word(ordinal, (old + 1) % 4, 0);
                    Ok(())
                },
            )
            .unwrap();
            let ordinal = if index < 4 {
                h.word(NODES + index * 0x130 + 8, 0)
            } else {
                u32::MAX
            };
            let mut line = format_result("G", variant * 32 + mode, eax, &h, &stack);
            line.push_str(&format!(" {calls} {ordinal:08x}"));
            lines.push(line);
        }
    }
    lines
}
#[test]
fn branches_and_shared_results() {
    let mut heap = fixture();
    let mut stack = X87Stack::EMPTY;
    heap.set_word(PAIR + 4, 0, 0);
    let eax = node_lookup_5b40(&mut heap, &mut stack, MESH, PAIR, 0, IMAGE, |_, _, _| {
        panic!("mode 0 must not refresh")
    })
    .unwrap();
    assert_eq!(eax, IMAGE + 0x25bc8);
    for (i, expected) in [
        0x2020, 0x4040, 0, 0xffff, 0x1010, 0x3030, 0, 0, 0, 0, 0, 0, 0,
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            heap.word(eax + 4 * i as u32, 0),
            if i < 6 { expected } else { 0xa5a5a5a5 }
        );
    }
    heap.set_word(PAIR + 4, 1, 0);
    let mut calls = 0;
    let eax = node_lookup_5b40(
        &mut heap,
        &mut stack,
        MESH,
        PAIR,
        0x18,
        IMAGE,
        |h, _, mesh| {
            assert_eq!(mesh, MESH);
            calls += 1;
            h.set_word(NODES + 0x130 + 8, 2, 0);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(calls, 1);
    assert_eq!(heap.word(eax + 0x24, 0), NODES + 0x130 + 0xa0);
    assert_eq!(heap.word(eax + 0x28, 0), NODES + 0x130 + 0x60);
    assert_eq!(heap.word(eax + 0x2c, 0), NODES + 0x130 + 0x20);
    assert_eq!(heap.word(eax + 0x30, 0), LIST + 14);
    heap.set_word(PAIR + 4, 4, 0);
    assert_eq!(
        node_lookup_5b40(&mut heap, &mut stack, MESH, PAIR, 0x1c, IMAGE, |_, _, _| {
            panic!("out-of-range must not refresh")
        })
        .unwrap(),
        0
    );
    assert_eq!(heap.word(eax + 0x30, 0), LIST + 14);
}

#[test]
#[ignore = "requires x86 GOG oracle"]
fn native_lookup() {
    let exe = std::env::var_os("FPARKAN_ANIMESH_NODE_LOOKUP_ORACLE").unwrap();
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let output = std::process::Command::new(exe).arg(root).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    let actual: Vec<_> = text
        .lines()
        .filter(|l| l.starts_with("L ") || l.starts_with("C ") || l.starts_with("G "))
        .collect();
    let mut expected = lines();
    expected.extend(generated_lines());
    assert_eq!(expected.len(), actual.len());
    for (rust, native) in expected.iter().zip(actual) {
        assert_eq!(rust, native);
    }
}
