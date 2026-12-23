use super::{build_564e0, perspective_56500, X87Stack};
use std::panic::{catch_unwind, AssertUnwindSafe};

mod perspective;
mod window;

type Case = (
    usize,
    u32,
    u32,
    u32,
    u16,
    u16,
    u32,
    usize,
    usize,
    usize,
    u32,
    [u128; 4],
);

const WORDS: usize = 0x568 / 4;
const ONE: u32 = 0x3f80_0000;
const RECT: [u32; 4] = [17, 23, 528, 337];
const PP: u32 = 0x4000_0010;
const PT: u32 = 0x4000_0014;

fn dispatch() -> [u32; 197] {
    let mut dispatch = [0; 197];
    dispatch[0x30 / 4] = 0x1001_d6f0;
    dispatch[0x78 / 4] = 0x1001_d280;
    dispatch
}

// Inputs from s7l3-vectors.py::make, without consulting ported functions.
fn make(window: bool, id: usize, alignment: u32) -> ([u32; WORDS], u32, u16, u32, u32) {
    let base = 0x3000_0000 + alignment;
    let mut w = std::array::from_fn(|i| 0xbaa0_0000 + i as u32);
    w[0] = (base + 0x10) & !15;
    w[0x31c / 4] = (base + 0x13b) & !15;
    w[0x510 / 4] = (base + 0x32f) & !15;
    let m = ((w[0] - base) / 4) as usize;
    let p = ((w[0x31c / 4] - base) / 4) as usize;
    for (j, word) in w[p..p + 120].iter_mut().enumerate() {
        *word = 0xbaf0_0000 + j as u32;
    }
    w[m..m + 16].copy_from_slice(&[
        ONE, 0, 0, 0xc1366666, 0, ONE, 0, 0x4212cccd, 0, 0, ONE, 0x40000000, 0, 0, 0, ONE,
    ]);
    w[20..39].copy_from_slice(&[
        0x3f000000,
        0x442f0000,
        if window { ONE } else { 0x3f851eb8 },
        0x3b4ccccd,
        0x3b4cccce,
        0x43a00000,
        0x43700000,
        0x3dcccccd,
        0x3f7d70a4,
        0,
        0,
        640,
        480,
        0,
        0,
        0,
        0,
        0x3f400000,
        if window { 0x3f0bda7b } else { 0x3f129369 },
    ]);
    w[0x514 / 4..0x550 / 4].copy_from_slice(&[0, 4, 1, 0, 1, 2, 0, 2, 3, 0, 3, 4, 4, 3, 2]);
    w[0x550 / 4..0x564 / 4].copy_from_slice(&if window {
        [0xbf000000, 0x3f400000, 0xbf800000, 0x40000000, 0x3f200000]
    } else {
        [0, 0, ONE, ONE, ONE]
    });
    w[WORDS - 1] = 0xba000000 | if window { 0x10000 } else { 0 };
    let mut flags = 6;
    let mut sw = 0;
    let mut mx = 0x1f80;
    match id {
        1 => flags = 4,
        2 => flags = 2,
        3 => flags = 0,
        4 => flags = 7,
        5 => w[m + 5] = 0xbf800000,
        6 => w[0x54 / 4] = 0x7fc12345,
        7 => w[0x50 / 4] = 0,
        8 => w[0x74 / 4..0x84 / 4].copy_from_slice(&[0xfffffffc, 0x7fffffff, 0, 0x80000001]),
        9..=19 => {
            w[33..37].copy_from_slice(&[0, 0, 639, 479]);
            w[WORDS - 1] |= 0x101;
            w[57..75].copy_from_slice(&[
                0, 0, 0, ONE, ONE, ONE, ONE, 0xbf800000, ONE, ONE, 0xbf800000, 0xbf800000, ONE,
                ONE, 0xbf800000, 0x3f000000, 0, 0,
            ]);
            w[p..p + 4].copy_from_slice(&[ONE, 0, 0, 0xbf800000]);
            match id {
                10..=13 => w[33 + id - 10] ^= 1,
                14 => w[WORDS - 1] ^= 0x100,
                15 => w[WORDS - 1] ^= 1,
                16 => w[p + 3] = ONE,
                17 => w[p + 3] = 0,
                18 => w[p + 3] = 0x7fc34567,
                19 => {
                    w[WORDS - 1] ^= 1;
                    flags = 0;
                    w[p + 3] = ONE;
                }
                _ => {}
            }
        }
        20 => w[m + 7] = 0x7f812345,
        21 => w[if window { 0x560 / 4 } else { 0x98 / 4 }] = 0,
        22 => {
            w[WORDS - 1] |= (if window { 0xfe0000 } else { 0 }) | 0xbbaa;
            w[33..37].copy_from_slice(&[0, 0, 639, 479]);
        }
        23 => flags = 15,
        24 => flags = 3,
        25 => flags = 5,
        26 => flags = 14,
        27 => {
            w[m + 11] = 1;
            sw = 0x4020;
            mx = 0x1fa2;
        }
        28 => {
            w[m..m + 16].copy_from_slice(&[
                0x3f7f699b, 0x3d8aaa98, 0x80000000, 0x43d88389, 0xbd8aaa98, 0x3f7f699b, 0,
                0x43ee88db, 0, 0, ONE, 0x416e8f25, 0, 0, 0, ONE,
            ]);
            w[0x54 / 4] = 0x41200000;
            w[0x50 / 4] = 0x3d4ccccd;
        }
        29 => {
            w[0x514 / 4..0x550 / 4].copy_from_slice(&[0, 1, 4, 0, 2, 1, 0, 3, 2, 0, 4, 3, 4, 2, 3])
        }
        30 => {
            w[0x7c / 4..0x84 / 4].copy_from_slice(&[1, 1]);
            w[WORDS - 1] |= 0x100;
            w[p..p + 4].copy_from_slice(&[ONE, 0, 0, 0]);
            w[57..75].fill(0);
        }
        31 => {
            w[0x74 / 4..0x84 / 4].copy_from_slice(&[0xfffffff4, 0xffffffe5, 789, 512]);
            flags = if window { 6 } else { 1 };
        }
        0 => {}
        _ => unreachable!(),
    }
    (w, base, sw, mx, flags)
}

fn slots(flags: u32) -> (u32, u32) {
    let pp = if flags & 2 != 0 { PP } else { 0 };
    let pt = if flags & 4 == 0 {
        0
    } else if flags & 8 != 0 {
        pp
    } else {
        PT
    };
    (pp, pt)
}

fn expected_writes(window: bool, flags: u32, base: u32, pp: u32, pt: u32) -> Vec<(u32, u32)> {
    let mut writes = Vec::new();
    if window && flags & 1 != 0 {
        if pp != 0 {
            writes.push((pp, 0));
            if pt != 0 {
                writes.push((pt, 0));
            }
        }
    } else {
        if pt != 0 {
            writes.push((pt, base.wrapping_add(0xe4)));
        }
        if pp != 0 {
            writes.push((pp, base.wrapping_add(0x12c)));
        }
    }
    writes
}

fn assert_words(actual: &[u32], expected: &[u32], label: &str) {
    assert_eq!(actual.len(), expected.len(), "{label}");
    for (i, (&actual, &expected)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(
            actual,
            expected,
            "{label} m+{:#05x}: actual {actual:08x}, original {expected:08x}",
            i * 4
        );
    }
}

fn return_address(slot: u32, pp: u32, pt: u32) -> u32 {
    match slot {
        0 => 0,
        1 => pp,
        2 => pt,
        _ => panic!("unknown return slot {slot}"),
    }
}

fn verify_cases(
    window: bool,
    cases: &[Case],
    rectangles: &[[u32; 4]],
    points: &[[u32; 18]],
    planes: &[[u32; 24]],
) {
    assert_eq!(cases.len(), 32);
    let dispatch = dispatch();
    for &(
        id,
        flags,
        fault,
        ret,
        sw,
        tags,
        mx,
        rect_group,
        point_group,
        plane_group,
        word564,
        regs,
    ) in cases
    {
        for alignment in [0, 4, 8, 12] {
            for depth in [0, 1] {
                let (mut m, base, sw_in, mut mxcsr, input_flags) = make(window, id, alignment);
                let label = format!("window={window} id={id} alignment={alignment} depth={depth}");
                assert_eq!(input_flags, flags, "{label}");
                let mut want = m;
                if rect_group != 0 {
                    want[0x84 / 4..0x94 / 4].copy_from_slice(&rectangles[rect_group - 1]);
                }
                if point_group != 0 {
                    want[0xe4 / 4..0x12c / 4].copy_from_slice(&points[point_group - 1]);
                }
                if plane_group != 0 {
                    let p = ((want[0x31c / 4] - base) / 4) as usize;
                    let words = &planes[plane_group - 1];
                    want[p..p + 24].copy_from_slice(words);
                    for (i, word) in words.iter().enumerate() {
                        want[p + 24 + 4 * i..p + 28 + 4 * i].fill(*word);
                    }
                }
                want[0x564 / 4] = word564;
                let mut stack = X87Stack {
                    status: sw_in,
                    ..X87Stack::EMPTY
                };
                if depth == 1 {
                    stack.fld_m32(ONE);
                }
                let (pp, pt) = slots(flags);
                let mut writes = Vec::new();
                let result = catch_unwind(AssertUnwindSafe(|| {
                    build_564e0(
                        &mut stack,
                        &mut mxcsr,
                        &dispatch,
                        &mut m,
                        base,
                        (flags & 1 != 0).then_some(RECT),
                        pp,
                        pt,
                        &mut |slot, value| writes.push((slot, value)),
                    )
                }));
                if fault == 0 {
                    assert_eq!(result.unwrap(), return_address(ret, pp, pt), "{label} EAX");
                } else {
                    let error = result.expect_err(&label);
                    let error = error
                        .downcast_ref::<String>()
                        .map(String::as_str)
                        .or_else(|| error.downcast_ref::<&str>().copied())
                        .unwrap();
                    assert!(
                        error.contains(&format!("Terrain.dll RVA {fault:#x}")),
                        "{label}: {error}"
                    );
                }
                assert_eq!(
                    writes,
                    expected_writes(window, flags, base, pp, pt),
                    "{label} writes"
                );
                assert_words(&m, &want, &label);
                let mut want_stack = X87Stack {
                    status: sw | if depth == 1 { 0x3800 } else { 0 },
                    tags: if depth == 1 { 0x3fff } else { tags },
                    ..X87Stack::EMPTY
                };
                if depth == 1 {
                    want_stack.st[0] = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f];
                }
                for (reg, value) in want_stack.st[4..8].iter_mut().zip(regs) {
                    reg.copy_from_slice(&value.to_le_bytes()[..10]);
                }
                assert_eq!(stack, want_stack, "{label} x87");
                assert_eq!(mxcsr, mx, "{label} MXCSR");
            }
        }
    }
}

#[test]
fn perspective_frustum_matches_original() {
    verify_cases(
        false,
        perspective::CASES,
        perspective::RECTANGLES,
        perspective::POINTS,
        perspective::PLANES,
    );
}

#[test]
fn window_frustum_matches_original() {
    verify_cases(
        true,
        window::CASES,
        window::RECTANGLES,
        window::POINTS,
        window::PLANES,
    );
}

#[test]
#[ignore = "requires the GOG capture s7l3-pers-live.hex"]
fn terrain_perspective_live_matches_original() {
    let path = std::env::var_os("FPARKAN_TERRAIN_PERS_LIVE").expect("FPARKAN_TERRAIN_PERS_LIVE");
    let trace = std::fs::read_to_string(path).unwrap();
    let dispatch = dispatch();
    let mut fresh = 0;
    let mut cached = 0;
    for line in trace.lines() {
        let row: Vec<u32> = line
            .split_whitespace()
            .map(|s| u32::from_str_radix(s, 16).unwrap())
            .collect();
        assert_eq!(row.len(), 710);
        let [line_id, rva, base, sw, mut mxcsr, depth, flags] = row[..7].try_into().unwrap();
        let label = format!("capture line {line_id:#x}, RVA {rva:#x}");
        assert_eq!(depth, 0, "{label}");
        let rect = (flags & 1 != 0).then(|| row[7..11].try_into().unwrap());
        let mut m: [u32; WORDS] = row[11..11 + WORDS].try_into().unwrap();
        if m[0x564 / 4] & 0xffff == 0x0101 {
            cached += 1;
        } else {
            fresh += 1;
        }
        let [fault, ret, first, second, sw_out, tags_out, mx_out] =
            row[11 + WORDS..18 + WORDS].try_into().unwrap();
        assert_eq!(fault, 0, "{label}");
        let expected = &row[18 + WORDS..];
        let (pp, pt) = slots(flags);
        let mut stack = X87Stack {
            status: sw.try_into().unwrap(),
            ..X87Stack::EMPTY
        };
        let mut writes = Vec::new();
        let mut write = |slot, value| writes.push((slot, value));
        let eax = match rva {
            0x564e0 => build_564e0(
                &mut stack, &mut mxcsr, &dispatch, &mut m, base, rect, pp, pt, &mut write,
            ),
            0x56500 => perspective_56500(
                &mut stack, &mut mxcsr, &dispatch, &mut m, base, rect, pp, pt, &mut write,
            ),
            _ => panic!("{label}"),
        };
        assert_eq!(eax, return_address(ret, pp, pt), "{label} EAX");
        assert_eq!(
            writes,
            expected_writes(false, flags, base, pp, pt),
            "{label} writes"
        );
        let (mut first_slot, mut second_slot) = (0xaaaaaaaa, 0xbbbbbbbb);
        for (slot, value) in writes {
            match slot {
                PP => first_slot = value,
                PT => second_slot = value,
                _ => panic!("{label} slot {slot:#x}"),
            }
        }
        assert_eq!(
            (first_slot, second_slot),
            (first, second),
            "{label} slot values"
        );
        assert_words(&m, expected, &label);
        assert_eq!(u32::from(stack.status), sw_out, "{label} SW");
        assert_eq!(u32::from(stack.tags), tags_out, "{label} tags");
        assert_eq!(mxcsr, mx_out, "{label} MXCSR");
    }
    assert_eq!((fresh, cached), (210, 1087));
    println!(
        "GOG Terrain perspective: {fresh} fresh, {cached} cached, {} masks / {} dwords",
        fresh + cached,
        (fresh + cached) * WORDS
    );
}
