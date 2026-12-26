use super::*;

mod ceil;

fn register(bytes: &str) -> [u8; 10] {
    assert_eq!(bytes.len(), 20);
    std::array::from_fn(|i| u8::from_str_radix(&bytes[2 * i..2 * i + 2], 16).unwrap())
}

fn initial_stack(mode: usize) -> X87Stack {
    X87Stack {
        status: [0, 0x120, 0x4020, 0x3022, 0x3800, 0, 0x4501][mode],
        tags: [0xffff, 0xffff, 0xffff, 0x0fff, 0x3fff, 0, 0xffff][mode],
        st: std::array::from_fn(|i| [0, 0, 0, 0, 0, 0, 0, 0x80 + i as u8, 0xff, 0x3f]),
    }
}

fn replay_floor(input: &str) -> (usize, Option<usize>) {
    replay_round(input, "F", floor_583b3)
}

fn replay_round(
    input: &str,
    kind_expected: &str,
    round: fn(&mut X87Stack, &mut u32, u64),
) -> (usize, Option<usize>) {
    let (mut count, mut reported) = (0, None);
    for row in input.lines().filter(|row| !row.is_empty()) {
        let mut words = row.split_whitespace();
        let kind = words.next().unwrap();
        assert!(reported.is_none());
        if kind == "OK" {
            reported = Some(words.next().unwrap().parse().unwrap());
            assert!(words.next().is_none());
            continue;
        }
        assert_eq!(kind, kind_expected);
        let mut next = || words.next().unwrap();
        let mode = usize::from_str_radix(next(), 16).unwrap();
        let bits = u64::from_str_radix(next(), 16).unwrap();
        let class = (kind_expected == "F").then(|| u32::from_str_radix(next(), 16).unwrap());
        let errno_post = u32::from_str_radix(next(), 16).unwrap();
        let mut short = || u16::from_str_radix(next(), 16).unwrap();
        let [cw0, sw0, tw0] = [short(), short(), short()];
        let st0 = register(next());
        let integer = u64::from_str_radix(next(), 16).unwrap();
        let mut short = || u16::from_str_radix(next(), 16).unwrap();
        let [cw1, sw1, tw1] = [short(), short(), short()];
        let st7 = register(next());
        assert!(words.next().is_none());

        let initial = initial_stack(mode);
        let mut stack = initial;
        let mut errno = 0x55ac00ff;
        if let Some(class) = class {
            assert_eq!(special_type_5ba77(bits), class, "raw class: {row}");
        }
        // X87Stack has an implicit CW of 0x007f at its public boundaries.
        assert_eq!((cw0, cw1), (0x007f, 0x007f), "control words: {row}");
        round(&mut stack, &mut errno, bits);
        assert_eq!(errno, errno_post, "errno: {row}");
        let mut rounded = X87Stack {
            status: sw0,
            tags: tw0,
            st: [[0; 10]; 8],
        };
        rounded.st[0] = st0;
        rounded.st[1..].copy_from_slice(&initial.st[..7]);
        assert_eq!(stack, rounded, "floor stack: {row}");
        assert_eq!(stack.fistp_m64() as u64, integer, "FISTP integer: {row}");
        let mut popped = X87Stack {
            status: sw1,
            tags: tw1,
            st: initial.st,
        };
        popped.st[7] = st7;
        assert_eq!(stack, popped, "FISTP stack: {row}");
        count += 1;
    }
    (count, reported)
}

#[test]
fn floor_matches_original_vectors() {
    assert_eq!(replay_floor(FLOOR_VECTORS), (36, None));
}

#[test]
#[ignore = "requires the native s7m27-floor.log table"]
fn floor_matches_original_full() {
    let path = std::env::var_os("FPARKAN_S7M27_FLOOR").expect("set FPARKAN_S7M27_FLOOR");
    assert_eq!(
        replay_floor(&std::fs::read_to_string(path).unwrap()),
        (2072, Some(2072))
    );
}

// Rows from s7m27-floor.log, captured from GOG Terrain.dll RVA 0x583b3.
const FLOOR_VECTORS: &str = r#"F 0 0000000000000000 0 55ac00ff 007f 7800 7fff 00000000000000000000 0000000000000000 007f 4000 ffff 00000000000000000000
F 0 8000000000000000 0 55ac00ff 007f 7800 7fff 00000000000000000080 0000000000000000 007f 4000 ffff 00000000000000000080
F 0 0000000000000001 0 55ac00ff 007f 3922 7fff 00000000000000000000 0000000000000000 007f 0122 ffff 00000000000000000000
F 0 8000000000000001 0 55ac00ff 007f 3922 3fff 0000000000000080ffbf ffffffffffffffff 007f 0122 ffff 0000000000000080ffbf
F 0 0010000000000000 0 55ac00ff 007f 3920 7fff 00000000000000000000 0000000000000000 007f 0120 ffff 00000000000000000000
F 0 3fe0000000000000 0 55ac00ff 007f 3920 7fff 00000000000000000000 0000000000000000 007f 0120 ffff 00000000000000000000
F 0 bfe0000000000000 0 55ac00ff 007f 3920 3fff 0000000000000080ffbf ffffffffffffffff 007f 0120 ffff 0000000000000080ffbf
F 0 3ff0000000000000 0 55ac00ff 007f 7800 3fff 0000000000000080ff3f 0000000000000001 007f 4000 ffff 0000000000000080ff3f
F 0 3fefffffffffffff 0 55ac00ff 007f 3920 7fff 00000000000000000000 0000000000000000 007f 0120 ffff 00000000000000000000
F 0 3ff0000000000001 0 55ac00ff 007f 3920 3fff 0000000000000080ff3f 0000000000000001 007f 0120 ffff 0000000000000080ff3f
F 0 bff0000000000001 0 55ac00ff 007f 3920 3fff 000000000000008000c0 fffffffffffffffe 007f 0120 ffff 000000000000008000c0
F 1 bff0000000000001 0 55ac00ff 007f 3920 3fff 000000000000008000c0 fffffffffffffffe 007f 0120 ffff 000000000000008000c0
F 3 bff0000000000001 0 55ac00ff 007f 2922 03ff 000000000000008000c0 fffffffffffffffe 007f 3122 0fff 000000000000008000c0
F 4 bff0000000000001 0 55ac00ff 007f 3120 0fff 000000000000008000c0 fffffffffffffffe 007f 3920 3fff 000000000000008000c0
F 5 bff0000000000001 0 55ac00ff 007f 7d41 8000 00000000000000c0ffff 8000000000000000 007f 4541 c000 00000000000000c0ffff
F 6 bff0000000000001 0 55ac00ff 007f 3921 3fff 000000000000008000c0 fffffffffffffffe 007f 0121 ffff 000000000000008000c0
F 0 400aaaaaaaaaaaaa 0 55ac00ff 007f 3920 3fff 00000000000000c00040 0000000000000003 007f 0120 ffff 00000000000000c00040
F 0 41f0000000100000 0 55ac00ff 007f 7800 3fff 00000080000000801f40 0000000100000001 007f 4000 ffff 00000080000000801f40
F 0 43dfffffffffffff 0 55ac00ff 007f 7800 3fff 00f8ffffffffffff3d40 7ffffffffffffc00 007f 4000 ffff 00f8ffffffffffff3d40
F 0 c3e0000000000000 0 55ac00ff 007f 7800 3fff 00000000000000803ec0 8000000000000000 007f 4000 ffff 00000000000000803ec0
F 0 43e0000000000000 0 55ac00ff 007f 7800 3fff 00000000000000803e40 8000000000000000 007f 4001 ffff 00000000000000803e40
F 0 7fefffffffffffff 0 55ac00ff 007f 7800 3fff 00f8fffffffffffffe43 8000000000000000 007f 4001 ffff 00f8fffffffffffffe43
F 0 7ff0000000000000 1 55ac00ff 007f 3800 bfff 0000000000000080ff7f 8000000000000000 007f 0001 ffff 0000000000000080ff7f
F 5 7ff0000000000000 1 00000021 007f 3841 8000 0000000000000080ff7f 8000000000000000 007f 0041 c000 0000000000000080ff7f
F 0 fff0000000000000 2 55ac00ff 007f 3800 bfff 0000000000000080ffff 8000000000000000 007f 0001 ffff 0000000000000080ffff
F 5 fff0000000000000 2 00000021 007f 3841 8000 0000000000000080ffff 8000000000000000 007f 0041 c000 0000000000000080ffff
F 0 7ff8000000000000 3 00000021 007f 3800 bfff 00000000000000c0ff7f 8000000000000000 007f 0001 ffff 00000000000000c0ff7f
F 0 fff8123456789abc 3 00000021 007f 3800 bfff 00e0d5c4b3a291c0ffff 8000000000000000 007f 0001 ffff 00e0d5c4b3a291c0ffff
F 0 7ff0000000000001 4 00000021 007f 3801 bfff 00080000000000c0ff7f 8000000000000000 007f 0001 ffff 00080000000000c0ff7f
F 0 fff0000100000000 4 00000021 007f 3801 bfff 00000000000800c0ffff 8000000000000000 007f 0001 ffff 00000000000800c0ffff
F 0 7ff7ffffffffffff 4 00000021 007f 3801 bfff 00f8ffffffffffffff7f 8000000000000000 007f 0001 ffff 00f8ffffffffffffff7f
F 3 7ff7ffffffffffff 4 00000021 007f 2823 0bff 00f8ffffffffffffff7f 8000000000000000 007f 3023 0fff 00f8ffffffffffffff7f
F 5 7ff7ffffffffffff 4 00000021 007f 3841 8000 00f8ffffffffffffff7f 8000000000000000 007f 0041 c000 00f8ffffffffffffff7f
F 6 7ff7ffffffffffff 4 00000021 007f 7d01 bfff 00f8ffffffffffffff7f 8000000000000000 007f 4501 ffff 00f8ffffffffffffff7f
F 0 ffffffffffffffff 3 00000021 007f 3800 bfff 00f8ffffffffffffffff 8000000000000000 007f 0001 ffff 00f8ffffffffffffffff
F 0 400fffffffffffff 0 55ac00ff 007f 3920 3fff 00000000000000c00040 0000000000000003 007f 0120 ffff 00000000000000c00040
"#;
