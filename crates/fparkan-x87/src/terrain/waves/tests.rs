use super::*;

const WAVE: u32 = 0x32000000;
const TEXTURE: u32 = 0x32100000;
const RECORDS: u32 = 0x32200000;
const DRIVER: u32 = 0x32300000;
const SURFACE: u32 = 0x32400000;
const PIXELS: u32 = 0x32500000;
const PIXEL_WORDS: usize = 640 * 640 * 2 / 4;

// Fixture from s7m12-wave.cpp (Terrain.dll 0x2bf50, Ngi32.dll 0x10090,
// 0x107b0, 0x10b80, 0x10b30).
fn fixture(input: &[u32; 14], vtable: u32) -> (Heap, Globals, FormatTable, X87Stack) {
    let mut heap = Heap::default();
    let [_, w, h, caps, px, py, _, _, sw, depth, _, _, _, index] = *input;
    heap.blocks
        .insert(WAVE, vec![vtable, TEXTURE, 0xbad00004, 0x80]);
    let mut texture = vec![0; 34];
    texture[0] = LOCKABLE_VTABLE;
    texture[3] = 1;
    texture[9] = RECORDS;
    texture[10] = 1;
    texture[12] = index;
    texture[13] = SURFACE;
    texture[15] = w;
    texture[16] = h;
    texture[22] = 7;
    texture[23] = 0xbaa50100;
    texture[32] = 2;
    texture[33] = 0xabcdfe00;
    heap.blocks.insert(TEXTURE, texture);
    let mut records = vec![0; 16];
    let first = index.wrapping_add(1) as usize * 8;
    records[first..first + 4].copy_from_slice(&[px, py, px.wrapping_add(w), py.wrapping_add(h)]);
    heap.blocks.insert(RECORDS, records);
    let mut driver = vec![0; 0x51c / 4];
    driver[0x474 / 4] = caps;
    heap.blocks.insert(DRIVER, driver);
    heap.blocks.insert(PIXELS, vec![0xa7a7a7a7; PIXEL_WORDS]);
    let globals = Globals {
        hresult: 0x99999999,
        driver_ptr: DRIVER,
        draw: 0,
        device: 0,
        window: 0,
    };
    let mut formats = [[0; 17]; 9];
    formats[7][1] = 16;
    let mut stack = X87Stack::EMPTY;
    assert!(depth <= 8);
    let top = (8 - depth) & 7;
    stack.status = sw as u16 | ((top as u16) << 11);
    for j in 0..depth as usize {
        stack.tags &= !(3 << ((top as usize + j) * 2));
        stack.st[j][7] = 0x80;
        stack.st[j][8] = 0x31 + j as u8;
        stack.st[j][9] = 0x40;
    }
    (heap, globals, formats, stack)
}

fn run(input: &[u32; 14], vtable: u32) -> (Heap, Globals, X87Stack, u32) {
    let (mut heap, mut globals, formats, mut stack) = fixture(input, vtable);
    let mut expected_texture = heap.blocks[&TEXTURE].clone();
    let expected_records = heap.blocks[&RECORDS].clone();
    let expected_driver = heap.blocks[&DRIVER].clone();
    let pitch = input[6];
    let offset = pitch.wrapping_mul(input[5]).wrapping_add(2 * input[4]);
    let mut calls = 0;
    let eax = generate_2bf50(
        &mut heap,
        &mut globals,
        &formats,
        &mut stack,
        WAVE,
        input[7],
        &mut calls,
        |calls, heap, surface, rect, desc, flags, event| {
            assert_eq!(*calls, 0);
            *calls = 1;
            assert_eq!((surface, rect, flags, event), (SURFACE, 0, 0x821, 0));
            assert_eq!(desc[0], 0x7c);
            assert_eq!(desc[1..], [0; 30]);
            assert_eq!(heap.word(WAVE + 8, 0), 0xbad00004);
            assert_eq!(heap.word(TEXTURE + 0x6c, 0), 0);
            desc[4] = pitch;
            desc[9] = PIXELS;
            input[11]
        },
        |calls, heap, surface, rect| {
            assert_eq!(*calls, 1);
            *calls = 2;
            assert_eq!((surface, rect), (SURFACE, 0));
            assert_eq!(heap.word(WAVE + 8, 0), TEXTURE + 0x6c);
            assert_eq!(heap.word(TEXTURE + 0x6c, 0), PIXELS);
            assert_eq!(heap.word(TEXTURE + 0x70, 0), offset);
            assert_eq!(heap.word(TEXTURE + 0x74, 0), pitch);
            assert!(heap.blocks.contains_key(&PIXELS));
            input[12]
        },
    );
    assert_eq!(calls, 2);
    assert_eq!(heap.blocks[&WAVE], [vtable, TEXTURE, TEXTURE + 0x6c, 0x80]);
    expected_texture[28..32].copy_from_slice(&[offset, pitch, input[1], input[2]]);
    assert_eq!(
        heap.blocks[&TEXTURE], expected_texture,
        "case {:08x}",
        input[0]
    );
    assert_eq!(heap.blocks[&RECORDS], expected_records);
    assert_eq!(heap.blocks[&DRIVER], expected_driver);
    assert_eq!(heap.blocks.len(), 5);
    (heap, globals, stack, eax)
}

fn hex_bytes(text: &str) -> Vec<u8> {
    if text == "-" {
        return Vec::new();
    }
    assert_eq!(text.len() & 1, 0);
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

// GOG Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
fn check_vectors(text: &str, vtable: u32) -> usize {
    let mut count = 0;
    for line in text.lines().filter(|line| !line.is_empty()) {
        let words: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(words.len(), 31);
        let word = |index: usize| u32::from_str_radix(words[index], 16).unwrap();
        let input = std::array::from_fn(word);
        let id = word(0);
        let (heap, globals, stack, eax) = run(&input, vtable);
        assert_eq!(eax, word(14), "case {id:08x} EAX");
        assert_eq!(globals.hresult, word(15), "case {id:08x} HRESULT");
        let texture = &heap.blocks[&TEXTURE];
        assert_eq!(
            texture[28..32],
            [word(16), word(17), word(18), word(19)],
            "case {id:08x} descriptor"
        );
        let expected_stack = X87Stack {
            status: word(20) as u16,
            tags: word(21) as u16,
            st: std::array::from_fn(|i| hex_bytes(words[22 + i]).try_into().unwrap()),
        };
        assert_eq!(stack, expected_stack, "case {id:08x} x87");
        let (w, h) = if input[3] & 0x20 == 0 {
            (input[1], input[2])
        } else {
            let side = input[1].max(input[2]);
            (side, side)
        };
        let bytes = hex_bytes(words[30]);
        assert_eq!(
            bytes.len(),
            (w * h * 2) as usize,
            "case {id:08x} byte count"
        );
        let mut expected_pixels = vec![0xa7a7a7a7; PIXEL_WORDS];
        for y in 0..h {
            for x in 0..w * 2 {
                let offset = (word(16) + y * word(17) + x) as usize;
                let shift = (offset & 3) * 8;
                let byte = bytes[(y * w * 2 + x) as usize];
                let dst = &mut expected_pixels[offset / 4];
                *dst = (*dst & !(255 << shift)) | (u32::from(byte) << shift);
            }
        }
        let pixels = &heap.blocks[&PIXELS];
        assert!(
            pixels == &expected_pixels,
            "case {id:08x} first differing pixel DWORD {:?}",
            pixels
                .iter()
                .zip(expected_pixels.iter())
                .position(|(a, b)| a != b)
        );
        count += 1;
    }
    count
}

#[test]
fn waves_match_original_vectors() {
    assert_eq!(check_vectors(SMALL, 0x100650b0), 20);
    // s7m12-wave.cpp also verifies the same slots in these two vtables.
    assert_eq!(check_vectors(SMALL, 0x100650bc), 20);
    assert_eq!(check_vectors(SMALL, 0x10065408), 20);
}

#[test]
#[ignore = "requires the original GOG Terrain wave vector table"]
fn waves_match_original_full() {
    let path = std::env::var_os("FPARKAN_S7M12_WAVE").expect("FPARKAN_S7M12_WAVE");
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(check_vectors(&text, 0x100650b0), 512);
}

#[test]
fn waves_128_map_matches_original_bytes() {
    let input = [0, 128, 128, 0, 0, 0, 256, 64, 0x420, 0, 0x1fa0, 0, 0, 0];
    let (heap, globals, stack, eax) = run(&input, 0x100650b0);
    assert_eq!(eax, 0);
    assert_eq!(globals.hresult, 0);
    assert_eq!(stack.status, 0x0020);
    assert_eq!(stack.tags, 0xffff);
    let pixels = &heap.blocks[&PIXELS];
    let texels: Vec<[i8; 2]> = pixels[..128 * 128 / 2]
        .iter()
        .flat_map(|word| {
            let [a, b, c, d] = word.to_le_bytes();
            [[a as i8, b as i8], [c as i8, d as i8]]
        })
        .collect();
    assert_eq!(texels.len(), 128 * 128);
    assert_eq!(
        &texels[..16],
        &[
            [64, 0],
            [64, 6],
            [63, 12],
            [61, 19],
            [59, 24],
            [56, 30],
            [53, 36],
            [49, 41],
            [45, 45],
            [41, 49],
            [36, 53],
            [30, 56],
            [24, 59],
            [19, 61],
            [12, 63],
            [6, 64],
        ]
    );
    assert_eq!(texels[16], [0, 64]);
    assert_eq!(texels[32], [-64, 0]);
    assert_eq!(texels[48], [0, -64]);
    let hash = texels
        .iter()
        .flatten()
        .fold(0xcbf29ce484222325_u64, |hash, &byte| {
            (hash ^ u64::from(byte as u8)).wrapping_mul(0x100000001b3)
        });
    assert_eq!(hash, 0x0b92dc6a9e482625);
    assert!(pixels[128 * 128 / 2..]
        .iter()
        .all(|&word| word == 0xa7a7a7a7));
}

#[test]
fn waves_select_clean_texture_page() {
    let input = [0, 128, 128, 0, 0, 0, 0, 0, 0x420, 0, 0x1fa0, 0, 0, u32::MAX];
    let (mut heap, _, _, mut stack) = fixture(&input, 0x100650b0);
    heap.blocks.get_mut(&RECORDS).unwrap()[8..12].copy_from_slice(&[0, 0, 128, 128]);
    let mut expected = heap.clone();
    let expected_texture = expected.blocks.get_mut(&TEXTURE).unwrap();
    expected_texture[12] = 0;
    expected_texture[28..32].copy_from_slice(&[0, 0, 128, 128]);
    let initial = stack;
    assert_eq!(select_page(&mut heap, &mut stack, TEXTURE, 0), 0);
    assert_eq!(heap, expected);
    assert_eq!(stack, initial);
}

const SMALL: &str = r#"00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000040 00000420 00000000 00001fa0 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 0420 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 -
00000001 00000000 00000003 00000000 00000001 00000003 00000003 00000040 0000473f 00000008 00001fa0 80000000 80004005 00000000 80004005 80004005 0000000b 00000003 00000000 00000003 473f 0000 00000000000000803140 00000000000000803240 00000000000000803340 00000000000000803440 00000000000000803540 00000000000000803640 00000000000000803740 00000000000000803840 -
00000002 00000004 00000000 00000000 00000000 00000000 00000008 00000080 00000000 00000004 00001fa0 00000000 00000000 ffffffff 00000000 00000000 00000000 00000008 00000004 00000000 2000 00ff 00000000000000803140 00000000000000803240 00000000000000803340 00000000000000803440 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 -
00000003 00000001 00000001 00000000 00000000 00000000 00000002 00000000 00000000 00000000 00001fa0 00000000 00000000 00000000 00000000 00000000 00000000 00000002 00000001 00000001 0020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000
00000004 00000001 00000001 00000000 00000000 00000000 00000002 00000080 00000000 00000000 00001fa0 00000000 00000000 00000000 00000000 00000000 00000000 00000002 00000001 00000001 0020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000800640 00000000001722aaf53f 00000000000000800640 00000000000000000000 8000
00000005 00000001 00000001 00000000 00000000 00000000 00000002 ffffffff 00000000 00000000 00001fa0 00000000 00000000 00000000 00000000 00000000 00000000 00000002 00000001 00000001 0020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000801f40 00000000001722aa0e40 00000000ffffffff1e40 00000000000000000000 0022
00000006 00000004 00000003 00000000 00000003 00000002 00000013 00000040 00000000 00000000 00001fa0 887601c2 00000001 ffffffff 00000001 00000001 0000002c 00000013 00000004 00000003 0020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000008effff0340 0000000000f8b3dd04c0 00000000000000800540 00000000000000800040 4000c0004000c000e0c92037e0c92037e03720c9e03720c9
00000007 00000003 00000004 00000020 00000001 00000001 0000000b 80000001 00004501 00000002 00001fa0 00000000 00000000 00000000 00000000 00000000 0000000d 0000000b 00000003 00000004 7121 0fff 00000000000000803140 00000000000000803240 00000000000000000000 00000000000000000000 00000000000000801e40 00000000001722aa0cc0 00000000010000801e40 00000000000000c00040 00110033008900bc0033008900bc0000008900bc0000004400bc000000440077
00000008 00000002 00000000 00000021 00000000 00000002 00000007 00000001 00000000 00000001 00001fa0 00000000 00000000 00000000 00000000 00000000 0000000e 00000007 00000002 00000000 3820 3fff 00000000000000803140 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 00000000000000000000 0000000000000080ff3f 0000000000000080ff3f 0100010001000100
00000009 00000000 00000003 00000020 00000002 00000003 0000000c 000000ff 0000473f 00000000 00001fa0 00000001 ffffffff 00000000 ffffffff ffffffff 00000028 0000000c 00000000 00000003 413f ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000004f00ff05c0 00000000000cd6dc06c0 00000000000000ff0640 00000000000000800040 ff00812380dd812380ddff0080ddff008023
0000000a 00000007 00000002 00000000 00000000 00000000 0000000e 00000081 00000000 00000000 00001fa0 00000000 00000000 00000000 00000000 00000000 00000000 0000000e 00000007 00000002 0020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 000000000021a5e503c0 0000000000fd87fb05c0 00000000000000810640 0000000000000080ff3f 8100e37e8cc8509b50658c38e3828100e37e8cc8509b50658c38e382
0000000b 00000003 00000002 00000404 00000001 00000002 0000000c 00123456 0000473f 00000000 00001fbf 80000000 80070057 00000000 80070057 80070057 0000001a 0000000c 00000003 00000002 413f ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 000000000099a29112c0 00000000008f3ffc1240 0000000000b0a2911340 0000000000000080ff3f 560cdd03d1f65606d707d6f9
0000000c 00000003 00000002 00000404 00000001 00000002 0000000c 00123456 0000473f 00000001 00001fbf 80000000 80070057 00000000 80070057 80070057 0000001a 0000000c 00000003 00000002 793f 3fff 00000000000000803140 00000000000000000000 00000000000000000000 00000000000000000000 000000000099a29112c0 00000000008f3ffc1240 0000000000b0a2911340 0000000000000080ff3f 560cdd03d1f65606d707d6f9
0000000d 00000003 00000002 00000404 00000001 00000002 0000000c 00123456 0000473f 00000002 00001fbf 80000000 80070057 00000000 80070057 80070057 0000001a 0000000c 00000003 00000002 713f 0fff 00000000000000803140 00000000000000803240 00000000000000000000 00000000000000000000 000000000099a29112c0 00000000008f3ffc1240 0000000000b0a2911340 0000000000000080ff3f 560cdd03d1f65606d707d6f9
0000000e 00000003 00000002 00000404 00000001 00000002 0000000c 00123456 0000473f 00000003 00001fbf 80000000 80070057 00000000 80070057 80070057 0000001a 0000000c 00000003 00000002 693f 03ff 00000000000000803140 00000000000000803240 00000000000000803340 00000000000000000000 000000000099a29112c0 00000000008f3ffc1240 0000000000b0a2911340 0000000000000080ff3f 560cdd03d1f65606d707d6f9
0000000f 00000003 00000002 00000404 00000001 00000002 0000000c 00123456 0000473f 00000004 00001fbf 80000000 80070057 00000000 80070057 80070057 0000001a 0000000c 00000003 00000002 613f 00ff 00000000000000803140 00000000000000803240 00000000000000803340 00000000000000803440 000000000099a29112c0 00000000008f3ffc1240 0000000000b0a2911340 0000000000000080ff3f 560cdd03d1f65606d707d6f9
00000010 00000003 00000002 00000404 00000001 00000002 0000000c 00123456 0000473f 00000005 00001fbf 80000000 80070057 00000000 80070057 80070057 0000001a 0000000c 00000003 00000002 597f c03f 00000000000000803140 00000000000000803240 00000000000000803340 00000000000000803440 000000000099a29112c0 00000000008f3ffc1240 0000000000b0a2911340 0000000000000080ff3f 000cdd03d1f65606d707d6f9
00000011 00000003 00000002 00000404 00000001 00000002 0000000c 00123456 0000473f 00000006 00001fbf 80000000 80070057 00000000 80070057 80070057 0000001a 0000000c 00000003 00000002 517f f00f 00000000000000803140 00000000000000803240 00000000000000803340 00000000000000803440 000000000099a29112c0 00000000008f3ffc1240 0000000000b0a2911340 0000000000000080ff3f 0000dd03d1f65606d707d6f9
00000012 00000003 00000002 00000404 00000001 00000002 0000000c 00123456 0000473f 00000007 00001fbf 80000000 80070057 00000000 80070057 80070057 0000001a 0000000c 00000003 00000002 497f fc03 00000000000000803140 00000000000000803240 00000000000000803340 00000000000000803440 000000000099a29112c0 00000000008f3ffc1240 0000000000b0a2911340 0000000000000080ff3f 0000dd03d1f65606d707d6f9
00000013 00000003 00000002 00000404 00000001 00000002 0000000c 00123456 0000473f 00000008 00001fbf 80000000 80070057 00000000 80070057 80070057 0000001a 0000000c 00000003 00000002 417f ff00 00000000000000803140 00000000000000803240 00000000000000803340 00000000000000803440 000000000099a29112c0 00000000008f3ffc1240 0000000000b0a2911340 0000000000000080ff3f 0000000000005606d707d6f9
"#;
