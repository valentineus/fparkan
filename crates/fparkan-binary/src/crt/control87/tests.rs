use super::*;

// GOG World3D.dll SHA-256 17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e,
// RVAs 0x1781f, 0x1786a, 0x178fc, s7m3-control-vectors.rs and s7m3-control.hex.
fn rows(text: &str) -> impl Iterator<Item = [u32; 8]> + '_ {
    text.lines().filter(|line| !line.is_empty()).map(|line| {
        line.split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .expect("8 control87 vector words")
    })
}

fn check_row(line: usize, row: [u32; 8]) {
    let [word, desired, mask, abstract_expected, hw_expected, before, eax, after] = row;
    assert_eq!(
        abstract_cw(word),
        abstract_expected,
        "line {line} abstract_cw"
    );
    assert_eq!(hw_cw(desired), hw_expected, "line {line} hw_cw");
    assert_eq!((word & 0x1f3f) | 0x40, before, "line {line} FSTCW");
    let mut cw = before as u16;
    assert_eq!(control87(&mut cw, desired, mask), eax, "line {line} EAX");
    assert_eq!(u32::from(cw), after, "line {line} FLDCW");
}

#[test]
fn control87_matches_original_vectors() {
    let mut count = 0;
    for (line, row) in rows(CONTROL_VECTORS).enumerate() {
        check_row(line, row);
        count += 1;
    }
    assert_eq!(count, 24);
}

#[test]
#[ignore = "requires the original GOG control87 vector table"]
fn control87_all_words_match_original() {
    let path =
        std::env::var_os("FPARKAN_CRT_CONTROL_VECTORS").expect("FPARKAN_CRT_CONTROL_VECTORS");
    let text = std::fs::read_to_string(path).unwrap();
    let mut count = 0;
    for (line, row) in rows(&text).enumerate() {
        assert_eq!(row[0], 0xabcd0000 | line as u32, "line {line} input");
        check_row(line, row);
        count += 1;
    }
    assert_eq!(count, 65536);
    eprintln!("matched {count} control87 vectors covering every 16-bit input word");
}
const CONTROL_VECTORS: &str = "\
abcd0000 00000000 00000000 00020000 00000300 00000040 00020000 00000040\n\
abcd0001 000010e1 00000000 00020010 00000320 00000041 00020010 00000041\n\
abcd0002 001020c2 00000000 000a0000 00000310 00000042 000a0000 00000042\n\
abcd0004 003044a4 00000000 00020008 00000308 00000044 00020008 00000044\n\
abcd0008 00708c68 00000000 00020004 00000304 00000048 00020004 00000048\n\
abcd0010 00f01cf0 00000000 00020002 00000301 00000050 00020002 00000050\n\
abcd0020 01e03de0 00000000 00020001 00000700 00000060 00020001 00000060\n\
abcd003f 03b069df 00000000 000a001f 0000073d 0000007f 000a001f 0000007f\n\
abcd007f 0770e79f 00000000 000a001f 00000f3d 0000007f 000a001f 0000007f\n\
abcd0100 0f12ec00 00000000 00000000 00000000 00000140 00000000 00000340\n\
abcd0200 1e24dc00 00000000 00010000 00001300 00000240 00010000 00000240\n\
abcd0300 2d36cc00 00000000 00000000 00001000 00000340 00000000 00000340\n\
abcd0400 3c48bc00 00000000 00020100 00000302 00000440 00020100 00000440\n\
abcd0800 78807800 ffffffff 00020200 00000300 00000840 78807800 00000340\n\
abcd0c00 b4d83400 ffffffff 00020300 00000302 00000c40 b4d83400 00000342\n\
abcd1000 f110f000 c1159000 00060000 00000300 00001040 c1129000 00000040\n\
abcd207f e9b0c79f acb7bb27 000a001f 00000f3d 0000007f a8b8831f 00000f7f\n\
abcd227f 07d4a39f a4da6d27 0009001f 00001f3d 0000027f 04d1211f 0000067d\n\
abcd237f 16e6939f 20ebc627 0008001f 00001c3d 0000037f 00e2821f 0000087d\n\
abcd277f 533e4f9f 11312a27 0008011f 00001c3f 0000077f 11380b1f 00000f7f\n\
abcd11d2 0c839612 38ed2402 000c0002 00000811 00001152 08810402 00000250\n\
abcd5abc 5755319c ed36075c 0005020f 0000160d 00001a7c 4515011f 0000167d\n\
abcdf712 8b5ed8d2 13761742 000c0102 00001013 00001752 035e1042 00001052\n\
abcdffff 11dfef1f 7ddceea7 000c031f 00001c3f 00001f7f 11dcef1f 00001f7f";
