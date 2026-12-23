use super::*;

// GOG Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead,
// RVAs 0x2b8b0, 0x320f0, 0x30640. s7l4-test-rows.txt.
type Vector = (
    u32,
    u32,
    u16,
    u32,
    u32,
    u32,
    usize,
    [u32; 4],
    [u32; 4],
    u32,
    u32,
    u32,
    u16,
    u128,
    u128,
);

#[test]
fn shadow_planes_2b8b0_matches_original() {
    for (shade, expected) in [
        (0, 0x57c),
        (0x12345678, 0x12345bf4),
        (0xfffffb00, 0x7c),
        (0xffffff00, 0x47c),
    ] {
        assert_eq!(planes_2b8b0(shade), expected);
    }
}

fn heap_with_planes(shade: u32, pointer: u32, planes: &[u32]) -> Heap {
    let mut heap = Heap::default();
    let mut words = vec![0xbaadf00d; 0x1950 / 4];
    let offset = (pointer.wrapping_sub(shade) / 4) as usize;
    words[offset..offset + 24].copy_from_slice(planes);
    words[0x76c / 4] = pointer;
    heap.blocks.insert(shade, words);
    heap
}

fn expected_visibility_writes(heap: &mut Heap, shade: u32, sphere: [u32; 4], expected_eax: u32) {
    let words = heap.blocks.get_mut(&shade).unwrap();
    words[0x15e8 / 4..0x15f8 / 4].copy_from_slice(&sphere);
    if expected_eax & 0xff == 0 {
        words[0xd34 / 4] &= !0xff;
    }
}

#[test]
fn shadow_visibility_matches_original_vectors() {
    for (
        i,
        &(
            mode,
            shade,
            sw_input,
            depth,
            seed,
            offset,
            index,
            sphere,
            special_plane,
            radius,
            expected_eax,
            expected_edx,
            expected_sw,
            st6,
            st7,
        ),
    ) in VECTORS.iter().enumerate()
    {
        let mut planes = [[0, 0, 0, 0x43800000]; 6];
        planes[index] = special_plane;
        let pointer = shade.wrapping_add(offset);
        let mut heap = heap_with_planes(shade, pointer, planes.as_flattened());
        let mut expected_heap = heap.clone();
        let mut stack = X87Stack {
            status: sw_input,
            ..X87Stack::EMPTY
        };
        if depth != 0 {
            stack.fld_m32(0x3f800000);
        }
        let mut expected_stack = stack;
        expected_stack.status = expected_sw;
        expected_stack.tags = if depth == 0 { 0xffff } else { 0x3fff };
        expected_stack.st[6].copy_from_slice(&st6.to_le_bytes()[..10]);
        expected_stack.st[7].copy_from_slice(&st7.to_le_bytes()[..10]);
        let getter = planes_2b8b0(shade);
        let actual = if mode == 0 {
            let (eax, edx, ecx) = test_sphere_320f0(&mut stack, &heap, getter, seed, sphere);
            (eax, edx, ecx, sphere[3])
        } else {
            assert_eq!(mode, 1);
            assert_eq!(getter, seed);
            expected_visibility_writes(&mut expected_heap, shade, sphere, expected_eax);
            shadow_visibility_30640(&mut stack, &mut heap, shade, sphere)
        };
        assert_eq!(
            actual,
            (
                expected_eax,
                expected_edx,
                pointer.wrapping_add(expected_edx * 16),
                radius,
            ),
            "case {i} registers"
        );
        assert_eq!(stack, expected_stack, "case {i} x87");
        assert_eq!(heap, expected_heap, "case {i} memory");
    }
}

#[test]
fn shadow_sphere_320f0_early_return_reads_only_first_plane() {
    let shade = 0x01c7a164;
    let getter = planes_2b8b0(shade);
    let pointer = 0x60000000;
    let mut heap = Heap::default();
    heap.blocks.insert(getter, vec![0xbaadf00d; 0x1f4 / 4]);
    heap.set_word(getter + 0x1f0, pointer, 0);
    heap.blocks.insert(pointer, vec![0, 0, 0, 0xc0000000]);
    let expected_heap = heap.clone();
    let mut stack = X87Stack {
        status: 0x0020,
        ..X87Stack::EMPTY
    };
    assert_eq!(
        test_sphere_320f0(&mut stack, &heap, getter, 0xf2f20123, [0, 0, 0, 0x3f800000]),
        (0xf2f20100, 0, pointer)
    );
    let mut expected_stack = X87Stack {
        status: 0x0120,
        ..X87Stack::EMPTY
    };
    expected_stack.st[7].copy_from_slice(&0xc0008000000000000000_u128.to_le_bytes()[..10]);
    assert_eq!(stack, expected_stack);
    assert_eq!(heap, expected_heap);
}

#[test]
#[ignore]
fn terrain_shadow_visibility_live_matches_original() {
    let trace =
        std::env::var_os("FPARKAN_TERRAIN_SPHERE_LIVE").expect("FPARKAN_TERRAIN_SPHERE_LIVE");
    let text = std::fs::read_to_string(trace).unwrap();
    let mut counts = [0; 7];
    let mut total = 0;
    for row in text.lines().filter(|line| !line.is_empty()) {
        let row: [u32; 41] = row
            .split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .expect("41 sphere trace words");
        let [line, frame, shade, getter, pointer, sw_in, eax, edx, sw_after]: [u32; 9] =
            row[..9].try_into().unwrap();
        let original: [u32; 4] = row[9..13].try_into().unwrap();
        let expanded: [u32; 4] = row[13..17].try_into().unwrap();
        let case = (line, frame);
        assert_eq!(&original[..3], &expanded[..3], "{case:?} expanded center");
        assert_eq!(planes_2b8b0(shade), getter, "{case:?} plane getter");
        let mut heap = heap_with_planes(shade, pointer, &row[17..41]);
        let mut expected_heap = heap.clone();
        let input_stack = X87Stack {
            status: sw_in as u16,
            ..X87Stack::EMPTY
        };
        let mut stack = input_stack;
        let ecx = pointer.wrapping_add(16 * edx);
        assert_eq!(
            test_sphere_320f0(&mut stack, &heap, getter, getter, expanded),
            (eax, edx, ecx),
            "{case:?} direct sphere registers"
        );
        assert_eq!(stack.status as u32, sw_after, "{case:?} direct SW");
        assert_eq!(stack.tags, 0xffff, "{case:?} direct TW");
        assert_eq!(heap, expected_heap, "{case:?} direct memory");
        let mut stack = input_stack;
        assert_eq!(
            shadow_visibility_30640(&mut stack, &mut heap, shade, original),
            (eax, edx, ecx, expanded[3]),
            "{case:?} visibility registers and radius"
        );
        assert_eq!(stack.status as u32, sw_after, "{case:?} visibility SW");
        assert_eq!(stack.tags, 0xffff, "{case:?} visibility TW");
        expected_visibility_writes(&mut expected_heap, shade, original, eax);
        assert_eq!(heap, expected_heap, "{case:?} visibility memory");
        assert_eq!(eax & 0xff, u32::from(edx == 6), "{case:?} decision");
        counts[edx as usize] += 1;
        total += 1;
    }
    assert_eq!(total, 83);
    assert_eq!(counts, [0, 8, 0, 17, 0, 0, 58]);
    eprintln!(
        "matched {total} live sphere tests, {} reached LOD, {} rejected at plane 1, {} at plane 3",
        counts[6], counts[1], counts[3]
    );
}

#[rustfmt::skip]
const VECTORS: &[Vector] = &[
    // six positive distances
    (0, 0x032c4c20, 0x0000, 0, 0x6454abc9, 0x580, 0, [0x00000000, 0x00000000, 0x00000000, 0x3f800000], [0x00000000, 0x00000000, 0x00000000, 0x43800000], 0x3f800000, 0x64540001, 6, 0x0000, 0x00000000000000000000, 0x40078000000000000000),
    // reject on plane 0
    (0, 0x01c7a164, 0x0020, 0, 0xf2f20123, 0x5f4, 0, [0x00000000, 0x00000000, 0x00000000, 0x3f800000], [0x00000000, 0x00000000, 0x00000000, 0xc0000000], 0x3f800000, 0xf2f20100, 0, 0x0120, 0x00000000000000000000, 0xc0008000000000000000),
    // reject on plane 1
    (0, 0xf1234528, 0x4500, 0, 0xbaadf00d, 0x700, 1, [0x00000000, 0x00000000, 0x00000000, 0x3f800000], [0x00000000, 0x00000000, 0x00000000, 0xc0000000], 0x3f800000, 0xbaad0100, 1, 0x0100, 0x00000000000000000000, 0xc0008000000000000000),
    // reject on plane 2
    (0, 0x0817362c, 0x0027, 1, 0x00001234, 0x5d0, 2, [0x00000000, 0x00000000, 0x00000000, 0x3f800000], [0x00000000, 0x00000000, 0x00000000, 0xc0000000], 0x3f800000, 0x00003900, 2, 0x3927, 0x00000000000000000000, 0xc0008000000000000000),
    // reject on plane 3
    (0, 0x032c4c20, 0x0122, 1, 0x6454abc9, 0x580, 3, [0x00000000, 0x00000000, 0x00000000, 0x3f800000], [0x00000000, 0x00000000, 0x00000000, 0xc0000000], 0x3f800000, 0x64543900, 3, 0x3922, 0x00000000000000000000, 0xc0008000000000000000),
    // reject on plane 4
    (0, 0x01c7a164, 0x4100, 1, 0xf2f20123, 0x5f4, 4, [0x00000000, 0x00000000, 0x00000000, 0x3f800000], [0x00000000, 0x00000000, 0x00000000, 0xc0000000], 0x3f800000, 0xf2f23900, 4, 0x3900, 0x00000000000000000000, 0xc0008000000000000000),
    // reject on plane 5
    (0, 0xf1234528, 0x0420, 0, 0xbaadf00d, 0x700, 5, [0x00000000, 0x00000000, 0x00000000, 0x3f800000], [0x00000000, 0x00000000, 0x00000000, 0xc0000000], 0x3f800000, 0xbaad0100, 5, 0x0120, 0x00000000000000000000, 0xc0008000000000000000),
    // above tangency
    (0, 0x0817362c, 0x0000, 0, 0x00001234, 0x5d0, 2, [0x00000000, 0x00000000, 0x00000000, 0x3f800000], [0x00000000, 0x00000000, 0x00000000, 0xbf7fffff], 0x3f800000, 0x00000001, 6, 0x0000, 0x00000000000000000000, 0x40078000000000000000),
    // tangent
    (0, 0x032c4c20, 0x0020, 0, 0x6454abc9, 0x580, 2, [0x00000000, 0x00000000, 0x00000000, 0x3f800000], [0x00000000, 0x00000000, 0x00000000, 0xbf800000], 0x3f800000, 0x64544000, 2, 0x4020, 0x00000000000000000000, 0xbfff8000000000000000),
    // below tangency
    (0, 0x01c7a164, 0x4500, 1, 0xf2f20123, 0x5f4, 2, [0x00000000, 0x00000000, 0x00000000, 0x3f800000], [0x00000000, 0x00000000, 0x00000000, 0xbf800001], 0x3f800000, 0xf2f23900, 2, 0x3900, 0x00000000000000000000, 0xbfff8000010000000000),
    // negative zero
    (0, 0xf1234528, 0x0027, 1, 0xbaadf00d, 0x700, 3, [0x00000000, 0x00000000, 0x00000000, 0x80000000], [0x80000000, 0x80000000, 0x80000000, 0x80000000], 0x80000000, 0xbaad7800, 3, 0x7827, 0x80000000000000000000, 0x80000000000000000000),
    // negative radius
    (0, 0x0817362c, 0x0122, 1, 0x00001234, 0x5d0, 4, [0x00000000, 0x00000000, 0x00000000, 0xbf800000], [0x00000000, 0x00000000, 0x00000000, 0x3f800000], 0xbf800000, 0x00007800, 4, 0x7822, 0x00000000000000000000, 0x3fff8000000000000000),
    // qNaN in Y
    (0, 0x032c4c20, 0x4100, 0, 0x6454abc9, 0x580, 0, [0x00000000, 0x00000000, 0x00000000, 0x3f800000], [0x00000000, 0x7fc12345, 0x00000000, 0x00000000], 0x3f800000, 0x64544500, 0, 0x4501, 0x00000000000000000000, 0x7fffc123450000000000),
    // sNaN radius
    (0, 0x01c7a164, 0x0420, 0, 0xf2f20123, 0x5f4, 1, [0x00000000, 0x00000000, 0x00000000, 0xff806789], [0x00000000, 0x00000000, 0x00000000, 0x43800000], 0xff806789, 0xf2f24500, 0, 0x4521, 0x00000000000000000000, 0x40078000000000000000),
    // positive infinity
    (0, 0xf1234528, 0x0000, 0, 0xbaadf00d, 0x700, 4, [0x00000000, 0x00000000, 0x00000000, 0x3f800000], [0x00000000, 0x00000000, 0x00000000, 0x7f800000], 0x3f800000, 0xbaad0001, 6, 0x0000, 0x00000000000000000000, 0x40078000000000000000),
    // minus infinity vs minus infinity
    (0, 0x0817362c, 0x0020, 1, 0x00001234, 0x5d0, 0, [0x00000000, 0x00000000, 0x00000000, 0x7f800000], [0x00000000, 0x00000000, 0x00000000, 0xff800000], 0x7f800000, 0x00007800, 0, 0x7820, 0x00000000000000000000, 0xffff8000000000000000),
    // zero times infinity
    (0, 0x032c4c20, 0x4500, 1, 0x6454abc9, 0x580, 4, [0x00000000, 0x00000000, 0x00000000, 0x3f800000], [0x3f800000, 0x00000000, 0x7f800000, 0x00000000], 0x3f800000, 0x64547d00, 4, 0x7d01, 0x00000000000000000000, 0xffffc000000000000000),
    // subnormal in X
    (0, 0x01c7a164, 0x0027, 1, 0xf2f20123, 0x5f4, 5, [0x00000001, 0x00000000, 0x00000000, 0x00000000], [0x3f800000, 0x00000000, 0x00000000, 0x00000000], 0x00000000, 0xf2f23801, 6, 0x3827, 0x3f6a8000000000000000, 0x3f6a8000000000000000),
    // z+y first
    (0, 0xf1234528, 0x0122, 0, 0xbaadf00d, 0x700, 0, [0x3f800000, 0xcc000000, 0x4c000000, 0x00000000], [0x3f800000, 0x3f800000, 0x3f800000, 0x00000000], 0x00000000, 0xbaad0001, 6, 0x0022, 0x00000000000000000000, 0x40078000000000000000),
    // z+y loses one
    (0, 0x0817362c, 0x4100, 0, 0x00001234, 0x5d0, 5, [0xcc000000, 0x3f800000, 0x4c000000, 0x00000000], [0x3f800000, 0x3f800000, 0x3f800000, 0x00000000], 0x00000000, 0x00004000, 5, 0x4020, 0xc0188000000000000000, 0x00000000000000000000),
    // non-unit normal
    (0, 0x032c4c20, 0x0420, 0, 0x6454abc9, 0x580, 3, [0xbf400000, 0x00000000, 0x00000000, 0x3f800000], [0x40000000, 0x00000000, 0x00000000, 0x00000000], 0x3f800000, 0x64540100, 3, 0x0120, 0xbfffc000000000000000, 0xbfffc000000000000000),
    // inexact product in X
    (0, 0x01c7a164, 0x0000, 1, 0xf2f20123, 0x5f4, 5, [0x3f7fffff, 0x3f800000, 0x00000000, 0x00000000], [0x3f800001, 0xbf800000, 0x00000000, 0xb4000000], 0x00000000, 0xf2f23900, 5, 0x3920, 0x3fff8000000000000000, 0xbfe88000000000000000),
    // 100 plus 1 at equality
    (1, 0xf1234528, 0x0020, 1, 0xf1234aa4, 0x700, 1, [0x00000000, 0x00000000, 0x00000000, 0x3f800000], [0x00000000, 0x00000000, 0x00000000, 0xc2ca0000], 0x42ca0000, 0xf1237800, 1, 0x7820, 0x00000000000000000000, 0xc005ca00000000000000),
    // 100 plus 1 above
    (1, 0x0817362c, 0x4500, 1, 0x08173ba8, 0x5d0, 5, [0x00000000, 0x00000000, 0x00000000, 0x3f800000], [0x00000000, 0x00000000, 0x00000000, 0xc2c9ffff], 0x42ca0000, 0x08173801, 6, 0x3800, 0x00000000000000000000, 0xc005c9ffff0000000000),
    // 100 plus 1 below
    (1, 0x032c4c20, 0x0027, 0, 0x032c519c, 0x580, 4, [0x00000000, 0x00000000, 0x00000000, 0x3f800000], [0x00000000, 0x00000000, 0x00000000, 0xc2ca0001], 0x42ca0000, 0x032c0100, 4, 0x0127, 0x00000000000000000000, 0xc005ca00010000000000),
    // 100 plus small rounds
    (1, 0x01c7a164, 0x0122, 0, 0x01c7a6e0, 0x5f4, 2, [0x3f800000, 0x00000000, 0x00000000, 0x36600000], [0x00000000, 0x00000000, 0x00000000, 0xc2c80000], 0x42c80000, 0x01c74000, 2, 0x4022, 0x00000000000000000000, 0xc005c800000000000000),
    // 100 plus large rounds
    (1, 0xf1234528, 0x4100, 0, 0xf1234aa4, 0x700, 2, [0x3f800000, 0x00000000, 0x00000000, 0x4c000000], [0x00000000, 0x00000000, 0x00000000, 0xcc000019], 0x4c000019, 0xf1234000, 2, 0x4000, 0x00000000000000000000, 0xc0188000190000000000),
    // inexact sphere
    (1, 0x0817362c, 0x0420, 1, 0x08173ba8, 0x5d0, 3, [0x43342485, 0x44406209, 0x407bcf4e, 0x40a9fd72], [0x3edcb7f3, 0xbeef4321, 0x3f778800, 0xc3020222], 0x42d29fd7, 0x08173900, 3, 0x3920, 0x40059b50d30000000000, 0xc007cc13df0000000000),
    // unordered expanded radius
    (1, 0x032c4c20, 0x0000, 1, 0x032c519c, 0x580, 0, [0x00000000, 0x00000000, 0x00000000, 0x7f800001], [0x00000000, 0x00000000, 0x00000000, 0x43800000], 0x7fc00001, 0x032c7d00, 0, 0x7d01, 0x00000000000000000000, 0x40078000000000000000),
    // 100 minus 100
    (1, 0x01c7a164, 0x0020, 1, 0x01c7a6e0, 0x5f4, 5, [0x00000000, 0x00000000, 0x3f800000, 0xc2c80000], [0x3f800000, 0x3f800000, 0x3f800000, 0xbf800000], 0x00000000, 0x01c77800, 5, 0x7820, 0x00000000000000000000, 0x00000000000000000000),
    // 100 plus denormal
    (1, 0xf1234528, 0x4500, 0, 0xf1234aa4, 0x700, 1, [0x00000000, 0x00000000, 0x00000000, 0x00000001], [0x00000000, 0x00000000, 0x00000000, 0xc2c7ffff], 0x42c80000, 0xf1230001, 6, 0x0022, 0x00000000000000000000, 0x40078000000000000000),
    // maximum finite radius
    (1, 0x0817362c, 0x0027, 0, 0x08173ba8, 0x5d0, 3, [0x00000000, 0x00000000, 0x00000000, 0x7f7fffff], [0x00000000, 0x00000000, 0x00000000, 0xff7fffff], 0x7f7fffff, 0x08174000, 3, 0x4027, 0x00000000000000000000, 0xc07effffff0000000000),

];
