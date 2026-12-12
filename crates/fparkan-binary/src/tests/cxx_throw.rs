use crate::oracle::compare_abi;

type RaiseException<'a> = dyn FnMut(u32, u32, u32, &[u32]) + 'a;
type CxxThrow = fn(u32, u32, &mut RaiseException<'_>);

const ORIGINALS: &[(&str, u32, u32, CxxThrow)] = &[
    ("ai.dll", 0x1da10, 0x34058, |object, info, raise| {
        crate::ai::cxx_throw_exception(object, info, raise);
    }),
    ("ArealMap.dll", 0x2e20a, 0x3904c, |object, info, raise| {
        crate::arealmap::cxx_throw_exception(object, info, raise);
    }),
    ("Behavior.dll", 0x4c6e8, 0x59060, |object, info, raise| {
        crate::behavior::cxx_throw_exception(object, info, raise);
    }),
    ("iron3d.dll", 0xb442d, 0xe40a4, |object, info, raise| {
        crate::iron3d::cxx_throw_exception(object, info, raise);
    }),
    ("MisLoad.dll", 0x7d5b, 0xe030, |object, info, raise| {
        crate::misload::cxx_throw_exception(object, info, raise);
    }),
    ("services.dll", 0x12b23, 0x3a080, |object, info, raise| {
        crate::services::cxx_throw_exception(object, info, raise);
    }),
    ("Terrain.dll", 0x58327, 0x6408c, |object, info, raise| {
        crate::terrain::cxx_throw_exception(object, info, raise);
    }),
    ("Wizard.dll", 0x45c4, 0xc00c, |object, info, raise| {
        crate::wizard::cxx_throw_exception(object, info, raise);
    }),
];

// Input words and the six words captured at the RaiseException boundary in GOG.
const VECTORS: &[([u32; 2], [u32; 6])] = &[
    ([0, 0], [0xe06d_7363, 1, 3, 0x1993_0520, 0, 0]),
    (
        [0x1234_5678, 0x1005_a878],
        [0xe06d_7363, 1, 3, 0x1993_0520, 0x1234_5678, 0x1005_a878],
    ),
    (
        [0xffff_ffff, 0],
        [0xe06d_7363, 1, 3, 0x1993_0520, 0xffff_ffff, 0],
    ),
    (
        [0, 0xffff_ffff],
        [0xe06d_7363, 1, 3, 0x1993_0520, 0, 0xffff_ffff],
    ),
    (
        [0x8000_0000, 0x7fff_ffff],
        [0xe06d_7363, 1, 3, 0x1993_0520, 0x8000_0000, 0x7fff_ffff],
    ),
    (
        [0xa5a5_a5a5, 0x5555_5555],
        [0xe06d_7363, 1, 3, 0x1993_0520, 0xa5a5_a5a5, 0x5555_5555],
    ),
];

fn capture(throw: CxxThrow, object: u32, info: u32) -> [u32; 6] {
    let mut captured = None;
    throw(object, info, &mut |code, flags, count, parameters| {
        let &[magic, object, info] = parameters else {
            panic!("unexpected RaiseException parameters: {parameters:08x?}");
        };
        let call = [code, flags, count, magic, object, info];
        assert!(
            captured.replace(call).is_none(),
            "RaiseException called more than once"
        );
    });
    captured.expect("RaiseException was not called")
}

#[test]
fn cxx_throw_matches_recorded_vectors() {
    for &(module, entry, _, throw) in ORIGINALS {
        for &([object, info], expected) in VECTORS {
            assert_eq!(
                capture(throw, object, info),
                expected,
                "{module} RVA {entry:#010x}, object {object:#010x}, throw info {info:#010x}"
            );
        }
    }
}

#[test]
#[ignore = "requires original GOG DLLs and the Windows x86 oracle"]
fn cxx_throw_matches_originals() {
    let packets: Vec<_> = VECTORS
        .iter()
        .map(|&([object, info], _)| {
            let mut packet = vec![0xa5; 32];
            packet[..4].copy_from_slice(&object.to_le_bytes());
            packet[4..8].copy_from_slice(&info.to_le_bytes());
            packet
        })
        .collect();

    for &(module, entry, slot, throw) in ORIGINALS {
        compare_abi(module, entry, slot, "cxxthrow", &packets, |packet| {
            let object = u32::from_le_bytes(packet[..4].try_into().unwrap());
            let info = u32::from_le_bytes(packet[4..8].try_into().unwrap());
            let call = capture(throw, object, info);
            for (bytes, word) in packet[8..].chunks_exact_mut(4).zip(call) {
                bytes.copy_from_slice(&word.to_le_bytes());
            }
            1
        });
    }
}
