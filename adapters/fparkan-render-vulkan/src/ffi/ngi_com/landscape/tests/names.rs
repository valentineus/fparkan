use super::started_textures;
use std::panic::{catch_unwind, AssertUnwindSafe};

const ADDRESSES: [u32; 4] = [0x3a879000, 0x3a879200, 0x3a879400, 0x3a879600];

fn check_names(row: &str) {
    let fields: Vec<_> = row.split_ascii_whitespace().collect();
    assert_eq!(fields.len(), 19, "{row}");
    assert_eq!(fields[0], "N");
    let stem = if fields[1] == "-" {
        &[][..]
    } else {
        fields[1].as_bytes()
    };
    let hex = |index: usize| u32::from_str_radix(fields[index], 16).unwrap();
    let lost = hex(2) as usize;
    assert!(lost <= 4, "{row}");
    let mut addresses = ADDRESSES;
    if lost != 0 {
        addresses[lost - 1] = 0;
    }

    let (mut dx7, mut ngi) = started_textures();
    dx7.queue_news(addresses);
    let releases = dx7.release_log.len();
    let mut expected = ngi.heap.clone();
    let result = catch_unwind(AssertUnwindSafe(|| {
        ngi.landscape_names_eb1a(&mut dx7, stem)
    }));
    dx7.queue_news([]);
    let returned = [hex(11), hex(12), hex(13), hex(14)];
    if lost == 0 {
        assert_eq!(&fields[3..7], ["0"; 4], "{row}");
        assert_eq!(result.unwrap(), returned, "{row}");
    } else {
        let (ip, addr) = (hex(3), hex(4));
        assert_eq!((hex(5), hex(6), returned), (1, 0xc0000005, [0; 4]), "{row}");
        let fault = result.unwrap_err();
        assert_eq!(
            fault.downcast_ref::<String>().unwrap(),
            &format!("Terrain.dll RVA {ip:#x}: access to unmapped write address {addr:#x}"),
            "{row}"
        );
    }

    for (index, extra) in [4, 5, 5, 4].into_iter().enumerate() {
        let size = stem.len() + 1 + extra;
        let address = addresses[index];
        let output = fields[15 + index];
        assert_eq!(size.next_multiple_of(16), hex(7 + index) as usize, "{row}");
        if address == 0 {
            assert_eq!(output, "-", "{row}");
            continue;
        }
        let block = &ngi.heap.blocks[&address];
        assert_eq!(block.len(), size.div_ceil(4), "{row}, block {index}");
        assert_eq!(
            (block.len() * 4).next_multiple_of(16),
            hex(7 + index) as usize,
            "{row}"
        );
        let mut bytes = 0xbaadf00du32.to_le_bytes().repeat(size.div_ceil(4));
        if output != "-" {
            let end = output.len();
            bytes[..end].copy_from_slice(output.as_bytes());
            bytes[end] = 0;
        }
        let words = bytes
            .chunks_exact(4)
            .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
            .collect();
        assert!(expected.blocks.insert(address, words).is_none());
    }
    assert_eq!(ngi.heap, expected, "{row}");
    assert_eq!(dx7.release_log.len(), releases, "{row}");
}

#[test]
fn landscape_names_match_original() {
    // Terrain.dll 0xe8a0 @0xeb1a..0xece3, selected s7m25-paths.log rows.
    for row in r"
N - 0 0 0 0 0 10 10 10 10 3a879000 3a879200 3a879400 3a879600 .msh 1.wea 2.wea .map
N - 1 ebb4 0 1 c0000005 10 10 10 10 0 0 0 0 - - - -
N - 2 ec08 0 1 c0000005 10 10 10 10 0 0 0 0 .msh - - -
N - 3 ec62 0 1 c0000005 10 10 10 10 0 0 0 0 .msh 1.wea - -
N - 4 ecb6 0 1 c0000005 10 10 10 10 0 0 0 0 .msh 1.wea 2.wea -
N A 0 0 0 0 0 10 10 10 10 3a879000 3a879200 3a879400 3a879600 A.msh A1.wea A2.wea A.map
N xx 0 0 0 0 0 10 10 10 10 3a879000 3a879200 3a879400 3a879600 xx.msh xx1.wea xx2.wea xx.map
N XYZ 0 0 0 0 0 10 10 10 10 3a879000 3a879200 3a879400 3a879600 XYZ.msh XYZ1.wea XYZ2.wea XYZ.map
N XYZ 1 ebab 0 1 c0000005 10 10 10 10 0 0 0 0 - - - -
N XYZ 2 ebff 0 1 c0000005 10 10 10 10 0 0 0 0 XYZ.msh - - -
N XYZ 3 ec59 0 1 c0000005 10 10 10 10 0 0 0 0 XYZ.msh XYZ1.wea - -
N XYZ 4 ecad 0 1 c0000005 10 10 10 10 0 0 0 0 XYZ.msh XYZ1.wea XYZ2.wea -
N Land.msh 0 0 0 0 0 10 10 10 10 3a879000 3a879200 3a879400 3a879600 Land.msh.msh Land.msh1.wea Land.msh2.wea Land.msh.map
N DATA\MAPS\AutoMAP\land 4 ecad 0 1 c0000005 20 20 20 20 0 0 0 0 DATA\MAPS\AutoMAP\land.msh DATA\MAPS\AutoMAP\land1.wea DATA\MAPS\AutoMAP\land2.wea -
N DATA\MAPS\Tut_1\land 0 0 0 0 0 20 20 20 20 3a879000 3a879200 3a879400 3a879600 DATA\MAPS\Tut_1\land.msh DATA\MAPS\Tut_1\land1.wea DATA\MAPS\Tut_1\land2.wea DATA\MAPS\Tut_1\land.map
N Maps\aBc.2\land 0 0 0 0 0 20 20 20 20 3a879000 3a879200 3a879400 3a879600 Maps\aBc.2\land.msh Maps\aBc.2\land1.wea Maps\aBc.2\land2.wea Maps\aBc.2\land.map
N b 0 0 0 0 0 10 10 10 10 3a879000 3a879200 3a879400 3a879600 b.msh b1.wea b2.wea b.map
N jjjjjjjjj 0 0 0 0 0 10 10 10 10 3a879000 3a879200 3a879400 3a879600 jjjjjjjjj.msh jjjjjjjjj1.wea jjjjjjjjj2.wea jjjjjjjjj.map
N qqqqqqqqqqqqqqqq 0 0 0 0 0 20 20 20 20 3a879000 3a879200 3a879400 3a879600 qqqqqqqqqqqqqqqq.msh qqqqqqqqqqqqqqqq1.wea qqqqqqqqqqqqqqqq2.wea qqqqqqqqqqqqqqqq.map
".trim().lines() {
        check_names(row);
    }
}

#[test]
#[ignore = "requires the GOG Terrain.dll oracle output"]
fn landscape_names_match_original_full() {
    let path = std::env::var_os("FPARKAN_S7M25_PATHS")
        .expect("set FPARKAN_S7M25_PATHS to s7m25-paths.log");
    let text = std::fs::read_to_string(path).unwrap();
    let mut rows = text.lines();
    for _ in 0..88 {
        check_names(rows.next().unwrap());
    }
    assert_eq!(rows.next(), Some("OK 88"));
    assert_eq!(rows.next(), None);
}
