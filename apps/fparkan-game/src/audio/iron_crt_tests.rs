use super::{oracle::compare_abi, CrtRand};

// GOG iron3d.dll SHA-256 d1dc4ea8535e2069b0a05c9e8be2724dd438ba44cca7a83007d8b2e50f9e35fa.
// RVA 0xb47a6: (previous state, seed). The final state and EAX both equal the seed.
const SEEDS: [(u32, u32); 8] = [
    (0xa5a5_a5a5, 0),
    (0xa5a5_a5a5, 1),
    (0xa5a5_a5a5, 0x7fff_ffff),
    (0xa5a5_a5a5, 0x8000_0000),
    (0xa5a5_a5a5, 0xffff_ffff),
    (0xa5a5_a5a5, 0x1234_5678),
    (0xa5a5_a5a5, 0xdead_beef),
    (0xa5a5_a5a5, 0xa5c0_efbe),
];

// RVA 0xb47b0: (initial state, call count, final EAX, final state).
const RAND_SPANS: [(u32, u32, u32, u32); 12] = [
    (0, 1, 0x0026, 0x0026_9ec3),
    (1, 1, 0x0029, 0x0029_e2c0),
    (0x7fff_ffff, 1, 0x0023, 0x8023_5ac6),
    (0x8000_0000, 1, 0x0026, 0x8026_9ec3),
    (0xffff_ffff, 1, 0x0023, 0x0023_5ac6),
    (0x1234_5678, 1, 0x33e9, 0xb3e9_7b5b),
    (0xdead_beef, 1, 0x47a1, 0xc7a1_ddf6),
    (0xa5c0_efbe, 1, 0x1dcc, 0x1dcc_4789),
    (1, 2, 0x4823, 0xc823_f683),
    (0x1234_5678, 10, 0x342d, 0x342d_28ba),
    (0xffff_ffff, 65_537, 0x5464, 0xd464_5ac6),
    (0xdead_beef, 1_000_000, 0x59c8, 0xd9c8_9e2f),
];

fn run_rand_span(rng: &mut CrtRand, calls: u32) -> u32 {
    let mut eax = 0;
    for _ in 0..calls {
        eax = rng.next_u15();
    }
    eax
}

#[test]
fn crt_seed_matches_gog_vectors() {
    for (previous_state, seed) in SEEDS {
        let rng = CrtRand::new(seed);
        assert_eq!(
            rng.state, seed,
            "state {previous_state:#010x}, seed {seed:#010x}"
        );
    }
}

#[test]
fn crt_rand_spans_match_gog_vectors() {
    for (state, calls, eax, final_state) in RAND_SPANS {
        let mut rng = CrtRand { state };
        let result = run_rand_span(&mut rng, calls);
        assert_eq!(
            (result, rng.state),
            (eax, final_state),
            "state {state:#010x}, {calls} calls"
        );
    }
}

#[test]
#[ignore = "requires the GOG DLL and 32-bit Windows PowerShell"]
fn compare_gog_crt_seed_and_rand() {
    let seed_inputs = SEEDS.map(|(state, seed)| [state.to_le_bytes(), seed.to_le_bytes()].concat());
    compare_abi(
        "iron3d.dll",
        0xb47a6,
        0x105750,
        "rngseed",
        &seed_inputs,
        |bytes| {
            let (state_bytes, seed_bytes) = bytes.split_at_mut(4);
            let seed = u32::from_le_bytes(seed_bytes.try_into().unwrap());
            let rng = CrtRand::new(seed);
            state_bytes.copy_from_slice(&rng.state.to_le_bytes());
            rng.state
        },
    );

    let span_inputs =
        RAND_SPANS.map(|(state, calls, _, _)| [state.to_le_bytes(), calls.to_le_bytes()].concat());
    compare_abi(
        "iron3d.dll",
        0xb47b0,
        0x105750,
        "rngspan",
        &span_inputs,
        |bytes| {
            let (state_bytes, calls_bytes) = bytes.split_at_mut(4);
            let state = u32::from_le_bytes(state_bytes.try_into().unwrap());
            let calls = u32::from_le_bytes(calls_bytes.try_into().unwrap());
            let mut rng = CrtRand { state };
            let result = run_rand_span(&mut rng, calls);
            state_bytes.copy_from_slice(&rng.state.to_le_bytes());
            result
        },
    );
}
