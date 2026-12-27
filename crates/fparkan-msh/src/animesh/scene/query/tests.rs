use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{cell::Cell, path::PathBuf, process::Command};

const REQUEST: usize = 10 * 4;
const SCENE_WORDS: usize = 0x800 / 4;
const MESH_WORDS: usize = 0x20 / 4;
const RESPONSE: usize = (7 + SCENE_WORDS + MESH_WORDS + 1) * 4;
const SCENE: u32 = 0x2000;
const OUTER: u32 = 0x3000;
const MESH: u32 = 0x1000;
const TABLE: u32 = 0x4000;

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], index: usize, value: u32) {
    bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn packet(request: [u32; 10]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in request.into_iter().enumerate() {
        put(&mut bytes, i, value);
    }
    bytes
}

#[derive(Default)]
struct Event {
    calls: u32,
    receiver: u32,
    iid: u32,
    before: u32,
    same_output: u32,
}

impl Event {
    fn delegate(
        &mut self,
        q: &[u32; 10],
        output_address: *mut u32,
        receiver: u32,
        iid: u32,
        out: &mut u32,
    ) -> Result<u32, ()> {
        self.calls += 1;
        self.receiver = receiver;
        self.iid = iid;
        self.before = *out;
        self.same_output = u32::from(std::ptr::eq(out, output_address));
        if q[7] != 0 {
            *out = q[6];
        }
        Ok(q[5])
    }
}

fn call_scene(
    scene: &[u32; SCENE_WORDS],
    q: &[u32; 10],
    output_address: *mut u32,
    event: &mut Event,
    out: &mut u32,
) -> u32 {
    let reads = Cell::new(0);
    let outer = if q[2] == 0 { 0 } else { OUTER };
    let result = query_interface_1320(
        outer,
        q[1],
        out,
        |offset| {
            reads.set(reads.get() + 1);
            assert_eq!(offset & 3, 0);
            Ok(scene[offset as usize / 4])
        },
        |receiver, iid, out| event.delegate(q, output_address, receiver, iid, out),
    )
    .unwrap();
    assert_eq!(reads.get(), u32::from(outer == 0 || q[1] == 0x15));
    result
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let q = std::array::from_fn(|i| word(bytes, i));
    assert!(q[0] <= 3 && q[1] <= 0x3ff && q[2] <= 1 && q[3] <= 1 && q[7] <= 1);
    let mut scene = std::array::from_fn(|i| {
        q[9].wrapping_add((i as u32).wrapping_mul(0x9e37_79b9))
            .rotate_left(i as u32 & 31)
    });
    let mut mesh = std::array::from_fn::<_, MESH_WORDS, _>(|i| q[9] ^ (0x5312_0000 + i as u32));
    scene[0] = TABLE;
    scene[1] = if q[2] == 0 { 0 } else { OUTER };
    // Independent fixture address, bounded to the allocation above.
    let slot = (if q[0] == 3 { 0x68_u64 } else { 0x198_u64 })
        + 4 * (48 * u64::from(q[1] >> 8) + u64::from(q[1] & 255));
    scene[slot as usize / 4] = q[4];
    mesh[5] = TABLE;
    mesh[6] = if q[3] == 0 { 0 } else { SCENE };
    let mut out = q[8];
    let output_address = std::ptr::from_mut(&mut out);
    let mut event = Event::default();
    let eax = if q[0] == 3 {
        query_secondary_12d0(q[1], &mut out, |offset| {
            Ok::<_, ()>(scene[offset as usize / 4])
        })
        .unwrap()
    } else if q[0] == 0 {
        call_scene(&scene, &q, output_address, &mut event, &mut out)
    } else {
        let mut calls = 0;
        let eax = query_mesh_6f70(MESH, mesh[6], q[1], &mut out, |receiver, iid, out| {
            calls += 1;
            if q[0] == 2 && receiver == SCENE {
                assert_eq!(iid, q[1]);
                Ok(call_scene(&scene, &q, output_address, &mut event, out))
            } else {
                event.delegate(&q, output_address, receiver, iid, out)
            }
        })
        .unwrap();
        assert_eq!(calls, 1);
        eax
    };
    let reply = &mut bytes[REQUEST..];
    for (i, value) in [
        eax,
        out,
        event.calls,
        event.receiver,
        event.iid,
        event.before,
        event.same_output,
    ]
    .into_iter()
    .chain(scene)
    .chain(mesh)
    .chain([TABLE])
    .enumerate()
    {
        put(reply, i, value);
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_SCENE_QUERY_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh_scene_query.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll")).arg("--stdio");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn direct_offsets_and_delegation() {
    for (iid, offset) in [
        (0x15, 0x1ec),
        (0x115, 0x2ac),
        (0x302, 0x3e0),
        (0x305, 0x3ec),
        (0xff, 0x594),
        (u32::MAX, 0xc000_04d4),
    ] {
        let mut out = 17;
        let outer = if iid == 0x15 { OUTER } else { 0 };
        let result = query_interface_1320(
            outer,
            iid,
            &mut out,
            |actual| {
                assert_eq!(actual, offset);
                Ok::<_, ()>(0)
            },
            |_, _, _| panic!("unexpected delegation"),
        )
        .unwrap();
        assert_eq!((result, out), (0, 0));
        let result = query_interface_1320(
            outer,
            iid,
            &mut out,
            |_| Ok::<_, ()>(0x8000_0000),
            |_, _, _| panic!("unexpected delegation"),
        )
        .unwrap();
        assert_eq!((result, out), (1, 0x8000_0000));
    }
    let mut out = 77;
    let result = query_interface_1320(
        OUTER,
        0x115,
        &mut out,
        |_| panic!("unexpected slot read"),
        |receiver, iid, out| {
            assert_eq!((receiver, iid, *out), (OUTER, 0x115, 77));
            *out = 99;
            Ok::<_, ()>(0xdead_beef)
        },
    )
    .unwrap();
    assert_eq!((result, out), (0xdead_beef, 99));
    for (mesh, scene, expected) in [(u32::MAX - 7, 0, 0xc), (MESH, SCENE, SCENE)] {
        let result = query_mesh_6f70(mesh, scene, 0xff, &mut out, |receiver, iid, out| {
            assert_eq!((receiver, iid, *out), (expected, 0xff, 99));
            Ok::<_, ()>(0xf123_4567)
        })
        .unwrap();
        assert_eq!((result, out), (0xf123_4567, 99));
    }
}

#[test]
fn secondary_scene_resolves_loaded_owner_and_children() {
    let mut owner = [0_u32; 0x7bc / 4];
    let scene = 0x6000_0000;
    // AniMesh +0x1000 installs the primary scene address at +0x1b0.
    owner[0x1b0 / 4] = scene;
    owner[0x1f8 / 4] = 0x1234_5678;
    for (iid, offset, expected) in [
        (6, 0x1b0, scene),
        (0x18, 0x1f8, 0x1234_5678),
        (0x11, 0x1dc, 0),
    ] {
        let mut out = 0xaaaa_aaaa;
        let eax = query_secondary_12d0(iid, &mut out, |relative| {
            assert_eq!(relative + 0x130, offset);
            Ok::<_, ()>(owner[(relative as usize + 0x130) / 4])
        })
        .unwrap();
        assert_eq!((eax, out), (u32::from(expected != 0), expected));
    }
    let mut out = 17;
    let result = query_secondary_12d0(u32::MAX, &mut out, |offset| {
        assert_eq!(offset, 0xc000_03a4);
        Err("unmapped slot")
    });
    assert_eq!((result, out), (Err("unmapped slot"), 17));
}

#[test]
fn failed_callbacks_preserve_their_effects() {
    let mut out = 42;
    let result = query_interface_1320(
        0,
        0x15,
        &mut out,
        |_| Err("read"),
        |_, _, _| panic!("unexpected delegation"),
    );
    assert_eq!((result, out), (Err("read"), 42));
    let result = query_interface_1320(
        OUTER,
        0x115,
        &mut out,
        |_| panic!("unexpected slot read"),
        |_, _, out| {
            *out = 7;
            Err("delegate")
        },
    );
    assert_eq!((result, out), (Err("delegate"), 7));
    let result = query_mesh_6f70(MESH, SCENE, 0, &mut out, |_, _, out| {
        *out = 8;
        Err("mesh")
    });
    assert_eq!((result, out), (Err("mesh"), 8));
}

#[test]
#[ignore = "requires GOG AniMesh.dll and the standalone x86 fixture"]
fn fixed_vectors_match_original() {
    let mut inputs = Vec::new();
    for mode in 0..=3 {
        for iid in [0, 0x15, 0x115, 0x302, 0x305, 0xff, 0x3ff] {
            for outer in 0..=1 {
                for scene in 0..=1 {
                    for value in [0, 0x1234_5678] {
                        for write in 0..=1 {
                            inputs.push(packet([
                                mode,
                                iid,
                                outer,
                                scene,
                                value,
                                0xdead_beef,
                                0xaabb_ccdd,
                                write,
                                0xfedc_ba98,
                                0x7654_3210,
                            ]));
                        }
                    }
                }
            }
        }
    }
    for (input, (eax, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), eax);
        assert_eq!(
            actual,
            expected,
            "request {:08x?}",
            (0..10).map(|i| word(input, i)).collect::<Vec<_>>()
        );
    }
}

#[test]
#[ignore = "requires GOG AniMesh.dll and the standalone x86 fixture"]
fn generated_vectors_match_original() {
    let iid = prop_oneof![
        4 => proptest::sample::select(vec![0, 0x15, 0x115, 0x302, 0x305, 0xff, 0x3ff]),
        3 => 0_u32..=0x3ff,
    ];
    let value = prop_oneof![Just(0_u32), any::<u32>()];
    let strategy = (
        0_u32..=3,
        iid,
        any::<bool>(),
        any::<bool>(),
        value,
        any::<u32>(),
        any::<u32>(),
        any::<bool>(),
        any::<u32>(),
        any::<u32>(),
    );
    for seed in [
        property::seed(0x12d0),
        property::seed(0x1320),
        property::seed(0x6f70),
    ] {
        property::compare(
            "AniMesh.dll RVA 0x12d0/0x1320/0x6f70",
            seed,
            1024,
            strategy.clone(),
            |(mode, iid, outer, scene, value, result, written, write, out, pattern)| {
                packet([
                    mode,
                    iid,
                    u32::from(outer),
                    u32::from(scene),
                    value,
                    result,
                    written,
                    u32::from(write),
                    out,
                    pattern,
                ])
            },
            original,
            run,
        );
    }
}
