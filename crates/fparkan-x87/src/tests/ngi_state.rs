use crate::{
    ngi32::state::{get_render_state, set_blend_mode, set_render_state},
    oracle::compare_abi,
};

mod properties;

// GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
const BLEND: u32 = 0x8680;
const GET: u32 = 0x86e0;
const SET: u32 = 0x8700;
const CANARY: u32 = 0xa5a5_a5a5;
const OUTPUT: u32 = 0x1010_1010;
const FAILURE: u32 = 0x8000_4005;
const HRESULT: u32 = 0x1234_5678;
const EAX: u32 = 0xdeca_fbad;
const RENDERER: usize = 137;
const CACHE: usize = RENDERER + 71;
type Packet = [u32; 404];

struct Vector {
    input: Packet,
    expected: Packet,
    eax: u32,
}

fn packet(state: u32) -> Packet {
    let mut words = [CANARY; 404];
    words[..7].copy_from_slice(&[1, state, 123, OUTPUT, FAILURE, HRESULT, 0]);
    words[22] = EAX;
    words
}

fn numbered_cache(words: &mut Packet) {
    for (i, word) in words[CACHE..CACHE + 156].iter_mut().enumerate() {
        *word = 0x7f00_0000 | i as u32;
    }
}

fn blend_vector(input: Packet, calls: &[(u32, u32)]) -> Vector {
    let mut expected = input;
    expected[RENDERER + 61] = input[1];
    expected[6] = calls.len() as u32;
    for (i, &(state, value)) in calls.iter().enumerate() {
        expected[CACHE + state as usize] = value;
        expected[7 + 3 * i..10 + 3 * i].copy_from_slice(&[state, value, value]);
    }
    Vector {
        input,
        expected,
        eax: input[RENDERER + 61],
    }
}

fn blend_vectors() -> Vec<Vector> {
    // The observed device calls with an unset cache, in order.
    #[rustfmt::skip]
    const COLD: &[(u32, &[(u32, u32)])] = &[
        (u32::MAX, &[(0, 0)]),
        (0, &[(19, 2), (20, 1), (25, 8), (15, 0), (27, 0)]),
        (1, &[(19, 5), (20, 1), (25, 7), (15, 1), (27, 1)]),
        (2, &[(19, 5), (20, 2), (25, 7), (15, 1), (27, 1)]),
        (3, &[(19, 1), (20, 3), (25, 7), (15, 1), (27, 1)]),
        (4, &[(19, 5), (20, 6), (25, 7), (15, 1), (27, 1)]),
        (5, &[(19, 9), (20, 3), (25, 7), (15, 1), (27, 1)]),
        (6, &[(0, 18), (1, 0), (17, 1), (0, 16), (1, u32::MAX)]),
        (0x2000_0004, &[(19, 5), (20, 6), (25, 7), (15, 1), (27, 1)]),
        (0x0ccc_cccd, &[(20, 1), (25, 8), (15, 0), (27, 0), (19, 5)]),
    ];

    let mut vectors = Vec::new();
    for &(mode, calls) in COLD {
        let input = packet(mode);
        let cold = blend_vector(input, calls);
        let mut warm_input = cold.expected;
        warm_input[..RENDERER].copy_from_slice(&input[..RENDERER]);
        let repeat_calls: &[(u32, u32)] = if mode == 6 {
            &[(0, 18), (1, 0), (0, 16), (1, u32::MAX)]
        } else {
            &[]
        };
        vectors.push(cold);
        vectors.push(blend_vector(warm_input, repeat_calls));
    }

    let mut partial = packet(4);
    partial[RENDERER + 61] = 4;
    partial[CACHE + 19] = 5;
    partial[CACHE + 25] = 7;
    partial[CACHE + 27] = 1;
    vectors.push(blend_vector(partial, &[(20, 6), (15, 1)]));
    vectors
}

fn get_vectors() -> Vec<Vector> {
    [
        ((-71_i32) as u32, 12, CANARY),
        (u32::MAX, 12, CANARY),
        (0, 12, 0x7f00_0000),
        (19, 12, 0x7f00_0013),
        (155, 12, 0x7f00_009b),
        (156, 156, OUTPUT),
        (0x7fff_ffff, 0x7fff_ffff, OUTPUT),
        (0x8000_0000, 12, 0x7f00_0000),
    ]
    .into_iter()
    .map(|(state, eax, output)| {
        let mut input = packet(state);
        numbered_cache(&mut input);
        let mut expected = input;
        expected[3] = output;
        Vector {
            input,
            expected,
            eax,
        }
    })
    .collect()
}

fn set_vectors() -> Vec<Vector> {
    let mut unlocked = packet(19);
    numbered_cache(&mut unlocked);
    unlocked[RENDERER + 231] = 0x00a5_a5a5;

    let mut absent = unlocked;
    absent[0] = 0;
    let mut cached = unlocked;
    cached[CACHE + 19] = 123;
    let mut vectors = vec![
        Vector {
            input: absent,
            expected: absent,
            eax: EAX,
        },
        Vector {
            input: cached,
            expected: cached,
            eax: 19,
        },
    ];

    // Each state reads its own byte of the flag word.
    for (state, flags) in [(16, 0x80), (17, 0x8000), (18, 0x80_0000), (19, 0x8000_0000)] {
        let mut input = unlocked;
        input[1] = state;
        input[RENDERER + 231] = flags;
        vectors.push(Vector {
            input,
            expected: input,
            eax: state,
        });
    }

    let mut expected = unlocked;
    expected[5..10].copy_from_slice(&[FAILURE, 1, 19, 123, 123]);
    expected[CACHE + 19] = 123;
    vectors.push(Vector {
        input: unlocked,
        expected,
        eax: FAILURE,
    });

    // A failed device call still commits state 19. Retrying the same value
    // with that cache and HRESULT must skip the device entirely.
    let mut change = packet(19);
    change[RENDERER + 231] = 0;
    change[CACHE + 19] = 0;
    change[2] = 1;
    let mut failed = change;
    failed[5..10].copy_from_slice(&[FAILURE, 1, 19, 1, 1]);
    failed[CACHE + 19] = 1;
    vectors.push(Vector {
        input: change,
        expected: failed,
        eax: FAILURE,
    });
    let mut retry = failed;
    retry[6..10].copy_from_slice(&change[6..10]);
    retry[4] = 0;
    vectors.push(Vector {
        input: retry,
        expected: retry,
        eax: 19,
    });

    for (state, cache, flag_word, flags) in [
        (16, 87, 231, 0xa5a5_a500),
        (17, 88, 231, 0xa5a5_00a5),
        (18, 89, 231, 0xa500_a5a5),
        (19, 90, 231, 0x00a5_a5a5),
        (155, 226, 265, 0x00a5_a5a5),
        (156, 227, 266, 0xa5a5_a500),
        (u32::MAX, 70, 226, 0x0000_009b),
    ] {
        let mut input = packet(state);
        numbered_cache(&mut input);
        input[2] = 456;
        input[4] = 0;
        input[RENDERER + flag_word] = flags;
        let mut expected = input;
        expected[5..10].copy_from_slice(&[0, 1, state, 456, 456]);
        expected[RENDERER + cache] = 456;
        vectors.push(Vector {
            input,
            expected,
            eax: 0,
        });
    }
    vectors
}

fn run(rva: u32, bytes: &mut [u8]) -> u32 {
    let packet: &mut [[u8; 4]; 404] = bytes.as_chunks_mut::<4>().0.try_into().unwrap();
    let mut words = packet.map(u32::from_le_bytes);
    let [device, state, value, mut output, reply, mut hresult] = words[..6].try_into().unwrap();
    let input_eax = words[22];
    let mut renderer: [u32; 267] = words[RENDERER..].try_into().unwrap();
    let emit = |state: u32, value, observed: &[u32; 267]| {
        let pos = 7 + words[6] as usize * 3;
        let cache = 71_u32.wrapping_add(state) as usize;
        words[pos..pos + 3].copy_from_slice(&[state, value, observed[cache]]);
        words[6] += 1;
        reply
    };
    let eax = match rva {
        BLEND => set_blend_mode(&mut renderer, state, emit),
        GET => get_render_state(&renderer, state, &mut output, 12),
        SET => set_render_state(
            &mut renderer,
            device != 0,
            input_eax,
            &mut hresult,
            state,
            value,
            emit,
        ),
        _ => unreachable!(),
    };
    words[3] = output;
    words[5] = hresult;
    words[RENDERER..].copy_from_slice(&renderer);
    *packet = words.map(u32::to_le_bytes);
    eax
}

#[test]
fn state_functions_match_captured_packets() {
    for (rva, vectors) in [
        (BLEND, blend_vectors()),
        (GET, get_vectors()),
        (SET, set_vectors()),
    ] {
        for (case, vector) in vectors.into_iter().enumerate() {
            let mut bytes = vector.input.map(u32::to_le_bytes);
            let eax = run(rva, bytes.as_flattened_mut());
            assert_eq!(eax, vector.eax, "RVA {rva:x}, case {case}, EAX");
            for (index, (actual, expected)) in bytes
                .map(u32::from_le_bytes)
                .into_iter()
                .zip(vector.expected)
                .enumerate()
            {
                assert_eq!(actual, expected, "RVA {rva:x}, case {case}, DWORD {index}");
            }
        }
    }
}

fn compare_with_original(rva: u32, vectors: Vec<Vector>) {
    let inputs: Vec<_> = vectors
        .into_iter()
        .map(|vector| vector.input.map(u32::to_le_bytes).as_flattened().to_vec())
        .collect();
    compare_abi("Ngi32.dll", rva, 0x3a464, "ngidraw", &inputs, |bytes| {
        run(rva, bytes)
    });
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn set_blend_mode_matches_original() {
    compare_with_original(BLEND, blend_vectors());
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn get_render_state_matches_original() {
    compare_with_original(GET, get_vectors());
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn set_render_state_matches_original() {
    compare_with_original(SET, set_vectors());
}
