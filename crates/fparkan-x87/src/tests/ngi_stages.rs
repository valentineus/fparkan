use crate::{
    ngi32::{stages::set_texture_stages, texture::Texture},
    oracle::compare_abi,
};

// GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
const CANARY: u32 = 0xa5a5_a5a5;
const HRESULT: u32 = 0x1234_5678;
const STAGE_REPLY: u32 = 0x8000_4005;
const BIND_REPLY: u32 = 0x8765_4321;
const BLOCK_REPLY: u32 = 0x8876_01c2;
const OLD_MODE: u32 = 0x5555_5555;
const SURFACE_1: u32 = 0x1122_3344;
const SURFACE_2: u32 = 0x5566_7788;
const BUMP: [u32; 8] = [
    1,
    2,
    0x3f00_0000,
    0xbf80_0000,
    0x3f80_0000,
    0x7fc1_2345,
    0x3400_0000,
    0x8000_0000,
];
const BUMP_EVENTS: [[u32; 4]; 6] = [
    [0x94, 0, 7, 0x3f00_0000],
    [0x94, 0, 8, 0xbf80_0000],
    [0x94, 0, 9, 0x3f80_0000],
    [0x94, 0, 10, 0x7fc1_2345],
    [0x94, 0, 22, 0x3400_0000],
    [0x94, 0, 23, 0x8000_0000],
];
const BUMP_BINDS: [[u32; 4]; 2] = [[0x8c, 0, SURFACE_1, 1], [0x8c, 1, SURFACE_2, 2]];
const COUNT: usize = 16;
const EVENTS: usize = 17;
const TEXTURES: usize = 80;
const RENDERER: usize = 128;
const DESCRIPTOR: usize = 594;
const RECORDS: usize = 605;
const RECORDS_END: usize = 827;
type Packet = [u32; 896];

struct Vector {
    input: Packet,
    expected: Packet,
    eax: u32,
}

fn packet(mode: u32, first: u32, stages: u32, selectors: [u32; 4]) -> Packet {
    let mut packet = [CANARY; 896];
    packet[..8].copy_from_slice(&[
        1,
        mode,
        first,
        2,
        HRESULT,
        STAGE_REPLY,
        BIND_REPLY,
        BLOCK_REPLY,
    ]);
    packet[8..16].copy_from_slice(&BUMP);
    packet[COUNT] = 0;
    for (i, surface) in [SURFACE_1, SURFACE_2].into_iter().enumerate() {
        let texture = TEXTURES + i * 24;
        packet[texture] = 0;
        packet[texture + 1] = 1;
        packet[texture + 13] = surface;
    }

    let effective = if first == 0 { 0 } else { mode as usize };
    packet[RENDERER + 26..RENDERER + 30].fill(0);
    packet[RENDERER + 31] = stages;
    packet[RENDERER + 32 + effective] = (DESCRIPTOR * 4) as u32;
    packet[RENDERER + 46 + effective] = 0xc000 + effective as u32;
    packet[RENDERER + 60] = OLD_MODE;
    packet[DESCRIPTOR..RECORDS].fill(0);
    packet[DESCRIPTOR] = effective as u32;
    packet[DESCRIPTOR + 1] = 2;
    packet[DESCRIPTOR + 2] = (RECORDS * 4) as u32;
    packet[DESCRIPTOR + 6..DESCRIPTOR + 10].copy_from_slice(&selectors);
    packet
}

fn append_event(packet: &mut Packet, event: [u32; 4]) {
    let start = EVENTS + packet[COUNT] as usize * 4;
    assert!(start < EVENTS + 15 * 4);
    packet[start..start + 4].copy_from_slice(&event);
    packet[COUNT] += 1;
}

fn apply_expected(packet: &mut Packet, mode: u32, active: u32, before_hresult: u32) {
    let old_mode = packet[RENDERER + 60];
    append_event(packet, [0x9c, 0xc000 + mode, before_hresult, old_mode]);
    packet[4] = BLOCK_REPLY;
    packet[RENDERER + 30] = active;
    packet[RENDERER + 60] = mode;
}

fn repeat_packet(mut packet: Packet) -> Packet {
    packet[COUNT] = 0;
    packet[EVENTS..EVENTS + 15 * 4].fill(CANARY);
    packet
}

fn vectors() -> Vec<Vector> {
    let mut vectors = Vec::new();
    for mode in [10, 11] {
        let input = packet(mode, 32, 8, [0, 1, 3, 3]);
        let mut expected = input;
        for event in BUMP_EVENTS {
            append_event(&mut expected, event);
            expected[RENDERER + 266 + event[2] as usize] = event[3];
        }
        for event in BUMP_BINDS {
            append_event(&mut expected, event);
        }
        expected[RENDERER + 26..RENDERER + 30].copy_from_slice(&[1, 2, 0, 0]);
        expected[TEXTURES + 1] = 2;
        expected[TEXTURES + 25] = 2;
        apply_expected(&mut expected, mode, 2, BIND_REPLY);
        vectors.push(Vector {
            input,
            expected,
            eax: 0,
        });

        // Reapplying a mode with the textures and bump words cached still calls ApplyStateBlock.
        let input = repeat_packet(expected);
        let mut expected = input;
        apply_expected(&mut expected, mode, 2, BLOCK_REPLY);
        vectors.push(Vector {
            input,
            expected,
            eax: 0,
        });
    }

    for (stages, binds) in [(0, 0), (1, 1), (2, 2), (3, 2), (8, 2)] {
        for (records, eax) in [(0, 0), (1, 25), (2, 79)] {
            let mut input = packet(10, 32, stages, [0, 1, 3, 3]);
            for i in [0, 2, 4] {
                let [_, _, key, value] = BUMP_EVENTS[i];
                input[RENDERER + 266 + key as usize] = value;
            }
            input[DESCRIPTOR + 3] = records;
            input[RECORDS..RECORDS + 6].copy_from_slice(&[u32::MAX, 25, 0x1234, 3, 4, 0xfeed]);

            let mut expected = input;
            for i in [1, 3, 5] {
                let event = BUMP_EVENTS[i];
                append_event(&mut expected, event);
                expected[RENDERER + 266 + event[2] as usize] = event[3];
            }
            for (i, &event) in BUMP_BINDS[..binds].iter().enumerate() {
                append_event(&mut expected, event);
                expected[RENDERER + 26 + i] = event[3];
                expected[TEXTURES + i * 24 + 1] = 2;
            }
            apply_expected(
                &mut expected,
                10,
                2,
                if binds == 0 { HRESULT } else { BIND_REPLY },
            );
            if records >= 1 {
                expected[RENDERER + 71 + 25] = 0x1234;
            }
            if records == 2 {
                expected[RENDERER + 266 + 79] = 0xfeed;
            }
            vectors.push(Vector {
                input,
                expected,
                eax,
            });
        }
    }

    let input = packet(6, 1, 8, [0, 0, 3, 0]);
    let mut expected = input;
    for stage in [0, 1, 3] {
        append_event(&mut expected, [0x8c, stage, SURFACE_1, 1]);
    }
    expected[RENDERER + 26..RENDERER + 30].copy_from_slice(&[1, 1, 0, 1]);
    expected[TEXTURES + 1] = 4;
    apply_expected(&mut expected, 6, 2, BIND_REPLY);
    vectors.push(Vector {
        input,
        expected,
        eax: 0,
    });

    let input = repeat_packet(expected);
    let mut expected = input;
    apply_expected(&mut expected, 6, 2, BLOCK_REPLY);
    vectors.push(Vector {
        input,
        expected,
        eax: 0,
    });

    let mut input = packet(10, 0, 8, [3; 4]);
    input[DESCRIPTOR + 1] = 0;
    let mut expected = input;
    apply_expected(&mut expected, 0, 0, HRESULT);
    vectors.push(Vector {
        input,
        expected,
        eax: 0,
    });

    let mut input = packet(0, 0, 1, [3; 4]);
    input[DESCRIPTOR + 1] = 0;
    input[RENDERER + 26] = 1;
    let mut expected = input;
    append_event(&mut expected, [0x38, 1, 1, 0]);
    append_event(&mut expected, [0x8c, 0, 0, 0]);
    expected[TEXTURES + 1] = 0;
    expected[RENDERER + 26] = 0;
    apply_expected(&mut expected, 0, 0, BIND_REPLY);
    vectors.push(Vector {
        input,
        expected,
        eax: 0,
    });

    let mut input = packet(11, 32, 8, [0, 1, 3, 3]);
    input[0] = 0;
    vectors.push(Vector {
        input,
        expected: input,
        eax: 0,
    });
    vectors
}

fn run(bytes: &mut [u8]) -> u32 {
    let packet: &mut [[u8; 4]; 896] = bytes.as_chunks_mut::<4>().0.try_into().unwrap();
    let mut words = packet.map(u32::from_le_bytes);
    let [device, mode, first, second, mut hresult, stage_reply, bind_reply, block_reply] =
        words[..8].try_into().unwrap();
    let bump: [u32; 8] = words[8..16].try_into().unwrap();
    let descriptor: [u32; 11] = words[DESCRIPTOR..RECORDS].try_into().unwrap();
    let records: [[u32; 3]; 74] = words[RECORDS..RECORDS_END]
        .as_chunks::<3>()
        .0
        .try_into()
        .unwrap();
    let mut textures: [Texture; 2] = words[TEXTURES..RENDERER]
        .as_chunks::<24>()
        .0
        .try_into()
        .unwrap();
    let mut renderer: [u32; 466] = words[RENDERER..DESCRIPTOR].try_into().unwrap();
    let eax = set_texture_stages(
        &mut renderer,
        &mut textures,
        device != 0,
        &mut hresult,
        mode,
        first,
        second,
        &bump,
        |address| {
            assert_eq!(address as usize, DESCRIPTOR * 4);
            assert_eq!(descriptor[2] as usize, RECORDS * 4);
            (&descriptor, &records)
        },
        |event| {
            append_event(&mut words, event);
            match event[0] {
                0x38 => 0x2323,
                0x8c => bind_reply,
                0x94 => stage_reply,
                0x9c => block_reply,
                tag => panic!("unexpected Ngi32 stage event {tag:#x}"),
            }
        },
    );
    words[4] = hresult;
    words[TEXTURES..RENDERER].copy_from_slice(textures.as_flattened());
    words[RENDERER..DESCRIPTOR].copy_from_slice(&renderer);
    *packet = words.map(u32::to_le_bytes);
    eax
}

#[test]
fn set_texture_stages_matches_captured_packets() {
    for (case, vector) in vectors().into_iter().enumerate() {
        let mut bytes = vector.input.map(u32::to_le_bytes);
        assert_eq!(
            run(bytes.as_flattened_mut()),
            vector.eax,
            "case {case}, EAX"
        );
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
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn set_texture_stages_matches_original() {
    let inputs: Vec<_> = vectors()
        .into_iter()
        .map(|vector| vector.input.map(u32::to_le_bytes).as_flattened().to_vec())
        .collect();
    compare_abi("Ngi32.dll", 0x8750, 0x3a464, "ngidraw", &inputs, run);
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn gog_stage_descriptors_match_original() {
    use std::path::PathBuf;

    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let image = std::fs::read(root.join("Ngi32.dll")).unwrap();
    let read_word = |at| u32::from_le_bytes(image[at..at + 4].try_into().unwrap());
    let mut inputs = Vec::with_capacity(41);
    for i in 0..20 {
        let mut descriptor: [u32; 11] =
            std::array::from_fn(|j| read_word(0x36a30 + i * 44 + j * 4));
        let mode = descriptor[0];
        let records = (descriptor[2] - 0x1000_0000) as usize;
        assert!(descriptor[3] <= 74, "descriptor {i}");
        if i == 16 {
            use crate::ngi32::stages::{EMBM_DESCRIPTOR, EMBM_RECORDS};
            assert_eq!(descriptor, EMBM_DESCRIPTOR);
            for (j, &word) in EMBM_RECORDS.as_flattened().iter().enumerate() {
                assert_eq!(read_word(records + j * 4), word, "EMBM word {j}");
            }
        }
        descriptor[2] = (RECORDS * 4) as u32;
        let first = if mode == 10 || mode == 11 { 32 } else { 1 };
        let mut input = packet(mode, first, 8, [0; 4]);
        input[DESCRIPTOR..RECORDS].copy_from_slice(&descriptor);
        for j in 0..descriptor[3] as usize * 3 {
            input[RECORDS + j] = read_word(records + j * 4);
        }

        // Same two-surface packet as the immutable Vulkan reflection set.
        if i == 16 {
            let mut water = input;
            water[3..8].fill(0);
            water[8..16].copy_from_slice(&[2, 1, 0x3c23_d70a, 0, 0, 0x3c23_d70a, 0x3f80_0000, 0]);
            water[TEXTURES..DESCRIPTOR].fill(0);
            for (i, surface) in [1, 2].into_iter().enumerate() {
                water[TEXTURES + i * 24 + 1] = 1;
                water[TEXTURES + i * 24 + 13] = surface;
            }
            water[RENDERER + 31] = 2;
            water[RENDERER + 42] = (DESCRIPTOR * 4) as u32;
            water[RENDERER + 56] = 10;
            let mut bytes = water.map(u32::to_le_bytes);
            inputs.push(bytes.as_flattened().to_vec());
            assert_eq!(run(bytes.as_flattened_mut()), 0xb0);
            let output = bytes.map(u32::from_le_bytes);
            assert_eq!(output[COUNT], 6);
            assert_eq!(
                &output[EVENTS..EVENTS + 24],
                [
                    [0x94, 0, 7, 0x3c23_d70a],
                    [0x94, 0, 10, 0x3c23_d70a],
                    [0x94, 0, 22, 0x3f80_0000],
                    [0x8c, 0, 2, 2],
                    [0x8c, 1, 1, 1],
                    [0x9c, 10, 0, 0],
                ]
                .as_flattened()
            );
        }

        let mut bytes = input.map(u32::to_le_bytes);
        inputs.push(bytes.as_flattened().to_vec());
        assert_eq!(run(bytes.as_flattened_mut()), 0xb0, "descriptor {i}, EAX");
        let input = repeat_packet(bytes.map(u32::from_le_bytes));
        inputs.push(input.map(u32::to_le_bytes).as_flattened().to_vec());
    }
    compare_abi("Ngi32.dll", 0x8750, 0x3a464, "ngidraw", &inputs, run);
}
