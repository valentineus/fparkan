use std::cell::RefCell;

use crate::{
    ngi32::texture::{bind_texture, Texture},
    oracle::compare_abi,
};

// GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
const BIND: u32 = 0x8bf0;
const CANARY: u32 = 0xa5a5_a5a5;
const EAX: u32 = 0xdeca_fbad;
const HRESULT: u32 = 0x1234_5678;
const FAILURE: u32 = 0x8000_4005;
const SURFACE_1: u32 = 0x1122_3344;
const SURFACE_2: u32 = 0x5566_7788;
const TEXTURES: usize = 89;
const RENDERER: usize = 137;
type Packet = [u32; 404];

struct Vector {
    input: Packet,
    expected: Packet,
    eax: u32,
}

fn vectors() -> [Vector; 10] {
    #[rustfmt::skip]
    let cases = [
        // Stage, old and incoming handles, initial refs, device reply, texture 2 surface.
        // Observed refs, destructor receiver or zero, device surface if called.
        ((0, 0, 0, [1, 1], 0, SURFACE_2),                 ([1, 1], 0, None)),
        ((0, 1, 1, [1, 1], 0, SURFACE_2),                 ([1, 1], 0, None)),
        ((0, 0, 1, [1, 2], 0, SURFACE_2),                 ([2, 2], 0, Some(SURFACE_1))),
        ((1, 1, 0, [2, 2], 0, SURFACE_2),                 ([1, 2], 0, Some(0))),
        ((2, 1, 2, [1, 2], FAILURE, SURFACE_2),           ([0, 3], 1, Some(SURFACE_2))),
        ((3, 2, 1, [u32::MAX, 0], 0, SURFACE_2),          ([0, u32::MAX], 2, Some(SURFACE_1))),
        ((3, 1, 2, [0x8000_0000, 0x7fff_ffff], 0, SURFACE_2),
                                                        ([0x7fff_ffff, 0x8000_0000], 0, Some(SURFACE_2))),
        ((1, 1, 2, [2, 2], 0, SURFACE_1),                 ([1, 3], 0, Some(SURFACE_1))),
        ((2, 2, 0, [2, 1], FAILURE, SURFACE_2),           ([2, 0], 2, Some(0))),
        ((0, 0, 2, [2, 1], 0x8876_01c2, 0),              ([2, 2], 0, Some(0))),
    ];
    cases.map(
        |((stage, old, incoming, refs, reply, surface_2), (new_refs, destroyed, surface))| {
            let slot = RENDERER + 26 + stage as usize;
            let mut input = [CANARY; 404];
            input[..6].copy_from_slice(&[stage, incoming, EAX, HRESULT, reply, 0]);
            input[slot] = old;
            for (i, surface) in [SURFACE_1, surface_2].into_iter().enumerate() {
                let texture = TEXTURES + i * 24;
                input[texture] = 0;
                input[texture + 1] = refs[i];
                input[texture + 13] = surface;
            }

            let mut expected = input;
            expected[TEXTURES + 1] = new_refs[0];
            expected[TEXTURES + 25] = new_refs[1];
            if destroyed != 0 {
                expected[5] = 1;
                expected[6..10].copy_from_slice(&[0x38, destroyed, 1, old]);
            }
            let eax = if let Some(surface) = surface {
                let pos = 6 + expected[5] as usize * 4;
                expected[pos..pos + 4].copy_from_slice(&[0x8c, stage, surface, incoming]);
                expected[5] += 1;
                expected[slot] = incoming;
                expected[3] = reply;
                reply
            } else {
                EAX
            };
            Vector {
                input,
                expected,
                eax,
            }
        },
    )
}

fn run(bytes: &mut [u8]) -> u32 {
    let packet: &mut [[u8; 4]; 404] = bytes.as_chunks_mut::<4>().0.try_into().unwrap();
    let mut words = packet.map(u32::from_le_bytes);
    let [stage, incoming, eax, mut hresult, reply] = words[..5].try_into().unwrap();
    let mut textures: [Texture; 2] = words[TEXTURES..RENDERER]
        .as_chunks::<24>()
        .0
        .try_into()
        .unwrap();
    let mut renderer: [u32; 267] = words[RENDERER..].try_into().unwrap();
    let events = RefCell::new(&mut words[5..14]);
    let record = |tag, arg0, arg1, slot| {
        let mut events = events.borrow_mut();
        let pos = 1 + events[0] as usize * 4;
        events[pos..pos + 4].copy_from_slice(&[tag, arg0, arg1, slot]);
        events[0] += 1;
    };
    let eax = bind_texture(
        &mut renderer,
        &mut textures,
        stage,
        incoming,
        eax,
        &mut hresult,
        |receiver, flag, slot| {
            record(0x38, receiver, flag, slot);
            0x2323
        },
        |stage, surface, slot| {
            record(0x8c, stage, surface, slot);
            reply
        },
    );
    words[3] = hresult;
    words[TEXTURES..RENDERER].copy_from_slice(textures.as_flattened());
    words[RENDERER..].copy_from_slice(&renderer);
    *packet = words.map(u32::to_le_bytes);
    eax
}

#[test]
fn bind_texture_matches_captured_packets() {
    for (case, vector) in vectors().into_iter().enumerate() {
        let mut bytes = vector.input.map(u32::to_le_bytes);
        let eax = run(bytes.as_flattened_mut());
        assert_eq!(eax, vector.eax, "case {case}, EAX");
        for (index, (actual, expected)) in bytes
            .map(u32::from_le_bytes)
            .into_iter()
            .zip(vector.expected)
            .enumerate()
        {
            assert_eq!(actual, expected, "case {case}, DWORD {index}");
        }
    }
}

#[test]
fn mode_six_holds_three_references_to_the_same_texture() {
    // Ngi32.dll +0x8750 with descriptor +0x36be8 selects [0, 0, 3, 0].
    // A null first texture falls back to mode 0, descriptor +0x36a30.
    let mut renderer = [0; 267];
    let mut textures = [[0; 24]; 2];
    for (obj, surface) in textures.iter_mut().zip([SURFACE_1, SURFACE_2]) {
        obj[1] = 1;
        obj[13] = surface;
    }
    let mut hresult = HRESULT;
    for (handle, refs, commands) in [
        (1, [4, 1], Some(SURFACE_1)),
        (1, [4, 1], None),
        (2, [1, 4], Some(SURFACE_2)),
        (0, [1, 1], Some(0)),
    ] {
        let mut observed = Vec::new();
        for (stage, next) in [handle, handle, 0, handle].into_iter().enumerate() {
            bind_texture(
                &mut renderer,
                &mut textures,
                stage as u32,
                next,
                next,
                &mut hresult,
                |_, _, _| panic!("owner reference lost"),
                |slot, surface, _| {
                    observed.push((slot, surface));
                    0
                },
            );
        }
        assert_eq!(&renderer[26..30], &[handle, handle, 0, handle]);
        assert_eq!(textures.map(|obj| obj[1]), refs);
        if let Some(surface) = commands {
            assert_eq!(observed, [(0, surface), (1, surface), (3, surface)]);
        } else {
            assert!(observed.is_empty());
        }
    }
}

#[test]
fn device_failure_keeps_binding_and_equal_retry_skips_device() {
    let mut renderer = [0; 267];
    let mut textures = [[0; 24]; 2];
    for (obj, surface) in textures.iter_mut().zip([SURFACE_1, SURFACE_2]) {
        obj[1] = 1;
        obj[13] = surface;
    }
    let mut hresult = HRESULT;
    let mut events = Vec::new();
    for (incoming, reply, expected_eax, expected_hresult, refs) in [
        (1, FAILURE, FAILURE, FAILURE, [2, 1]),
        (1, 0, EAX, FAILURE, [2, 1]),
        (2, 0, 0, 0, [1, 2]),
        (0, FAILURE, FAILURE, FAILURE, [1, 1]),
        (0, 0, EAX, FAILURE, [1, 1]),
    ] {
        let result = bind_texture(
            &mut renderer,
            &mut textures,
            2,
            incoming,
            EAX,
            &mut hresult,
            |_, _, _| panic!("the owner retains a reference"),
            |stage, surface, slot| {
                events.push((stage, surface, slot));
                reply
            },
        );
        assert_eq!(result, expected_eax);
        assert_eq!(hresult, expected_hresult);
        assert_eq!(renderer[28], incoming);
        assert_eq!(textures.map(|obj| obj[1]), refs);
    }
    assert_eq!(events, [(2, SURFACE_1, 1), (2, SURFACE_2, 2), (2, 0, 0)]);
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn bind_texture_matches_original() {
    let inputs: Vec<_> = vectors()
        .into_iter()
        .map(|vector| vector.input.map(u32::to_le_bytes).as_flattened().to_vec())
        .collect();
    compare_abi("Ngi32.dll", BIND, 0x3a464, "ngidraw", &inputs, run);
}
