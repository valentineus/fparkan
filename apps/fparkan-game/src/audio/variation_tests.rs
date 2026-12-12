use super::super::oracle::compare_abi;
use super::{UnitAcknowledgement, VariationRng, ACKNOWLEDGEMENTS};

const SELECTOR_RVA: u32 = 0x8eb10;
const SIZE_SELECTOR_RVA: u32 = 0x8ecc0;
const VTABLE_RVA: u32 = 0xe6164;
const SEED: u32 = 0xabcd_1234;
const SEED_OFFSET: usize = 0x10;
const PREVIOUS_OFFSET: usize = 0x1c;
const BANK_OFFSET: usize = 0x20;
const SIZE_OFFSET: usize = 0x24;
const KEY_OFFSET: usize = 0x28;
const COUNT_OFFSET: usize = 0x2c;

// GOG iron3d.dll SHA-256 d1dc4ea8535e2069b0a05c9e8be2724dd438ba44cca7a83007d8b2e50f9e35fa.
// Captured output words: (seed, previous, bank, EAX).
type Recorded = (u32, i32, u32, u32);

// Inputs: (seed, previous, bank, count). The single tree key is 2.
const SELECTOR_CASES: [((u32, i32, u32, i32), Recorded); 11] = [
    ((SEED, 2, 2, -1), (SEED, -1, 2, 0)),
    ((SEED, 3, 2, 0), (SEED, -1, 2, 0)),
    ((SEED, 2, 2, -2), (SEED, -1, 2, 0)),
    ((SEED, 4, 2, 1), (SEED, 0, 2, 0x5100_0000)),
    ((SEED, -1, 2, 5), (0xda43_8fa5, 0, 2, 0x5100_0000)),
    ((SEED, 0, 2, 5), (0xa828_c509, 3, 2, 0x5100_0300)),
    ((SEED, 3, 2, 5), (0xda43_8fa5, 0, 2, 0x5100_0000)),
    ((SEED, 3, 2, 4), (0xa828_c509, 0, 2, 0x5100_0000)),
    ((SEED, 1, 1, 3), (SEED, -1, 1, 0)),
    ((SEED, 1, 3, 3), (SEED, -1, 3, 0)),
    ((0, -1, 2, 8), (0, 0, 2, 0x5100_0000)),
];

// (size, recorded bank). The input tree contains one bank of five entries at
// that key. All eight captures have the same final seed, previous and EAX.
const SIZE_CASES: [(u32, u32); 8] = [
    (0, 2),
    (1, 1),
    (2, 1),
    (3, 2),
    (4, 3),
    (5, 3),
    (6, 2),
    (u32::MAX, 2),
];

// Inputs: (previous, bank, size, tree key, count). These synthetic trees have
// a mismatched key, a missing bank or a singleton. UnitAcknowledgement uses
// fixed five-entry banks, so these rows only check the native recording.
const NATIVE_SIZE_CASES: [((i32, u32, u32, u32, i32), Recorded); 3] = [
    ((-1, 3, 2, 3, 5), (SEED, -1, 1, 0)),
    ((4, 3, 0, 2, -1), (SEED, -1, 2, 0)),
    ((4, 1, 5, 3, 1), (SEED, 0, 3, 0x5100_0000)),
];

fn packet(seed: u32, previous: i32, bank: u32, size: u32, key: u32, count: i32) -> Vec<u8> {
    let mut words = [0xa5a5_a5a5; 12];
    words[4..].copy_from_slice(&[
        seed,
        0x3780_0000,
        0,
        previous as u32,
        bank,
        size,
        key,
        count as u32,
    ]);
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn selector_rows() -> impl Iterator<Item = (Vec<u8>, Recorded)> {
    SELECTOR_CASES
        .into_iter()
        .map(|((seed, previous, bank, count), recorded)| {
            (packet(seed, previous, bank, 0, 2, count), recorded)
        })
}

fn size_rows() -> impl Iterator<Item = (Vec<u8>, Recorded)> {
    SIZE_CASES.into_iter().map(|(size, bank)| {
        (
            packet(SEED, 0, 0, size, bank, 5),
            (0xa828_c509, 3, bank, 0x5100_0300),
        )
    })
}

fn read_word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn write_word(bytes: &mut [u8], offset: usize, word: u32) {
    bytes[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
}

fn write_recorded(bytes: &mut [u8], (seed, previous, bank, eax): Recorded) -> u32 {
    write_word(bytes, SEED_OFFSET, seed);
    write_word(bytes, PREVIOUS_OFFSET, previous as u32);
    write_word(bytes, BANK_OFFSET, bank);
    eax
}

fn rng_word(rng: VariationRng) -> u32 {
    u32::from(rng.a) | (u32::from(rng.b) << 16)
}

fn tree_value(index: usize) -> u32 {
    0x5100_0000 + 0x100 * index as u32
}

fn call_rng_selector(bytes: &mut [u8]) -> u32 {
    let mut rng = VariationRng::from_clock(read_word(bytes, SEED_OFFSET));
    let mut previous = read_word(bytes, PREVIOUS_OFFSET) as i32;
    let bank = read_word(bytes, BANK_OFFSET);
    let count = read_word(bytes, COUNT_OFFSET) as i32;
    // The native virtual getter and tree lookup supply the length tested here.
    let length = if read_word(bytes, KEY_OFFSET) == bank && count > 0 {
        count as usize
    } else {
        0
    };
    let value = rng.choose(length, &mut previous).map_or(0, tree_value);
    write_word(bytes, SEED_OFFSET, rng_word(rng));
    write_word(bytes, PREVIOUS_OFFSET, previous as u32);
    value
}

fn call_acknowledgement(bytes: &mut [u8]) -> u32 {
    let mut voice = UnitAcknowledgement::new(read_word(bytes, SEED_OFFSET));
    voice.previous = read_word(bytes, PREVIOUS_OFFSET) as i32;
    let symbol = voice.next(read_word(bytes, SIZE_OFFSET));
    let (name, bank) = if let Some(name) = symbol.strip_suffix("_S") {
        (name, 1)
    } else if let Some(name) = symbol.strip_suffix("_B") {
        (name, 3)
    } else {
        (symbol.as_str(), 2)
    };
    let index = ACKNOWLEDGEMENTS
        .iter()
        .position(|entry| *entry == name)
        .unwrap_or_else(|| panic!("unknown acknowledgement {symbol}"));
    write_word(bytes, SEED_OFFSET, rng_word(voice.rng));
    write_word(bytes, PREVIOUS_OFFSET, voice.previous as u32);
    write_word(bytes, BANK_OFFSET, bank);
    tree_value(index)
}

fn check_capture(rows: impl Iterator<Item = (Vec<u8>, Recorded)>, call: impl Fn(&mut [u8]) -> u32) {
    for (index, (mut input, recorded)) in rows.enumerate() {
        let mut expected = input.clone();
        let expected_eax = write_recorded(&mut expected, recorded);
        let eax = call(&mut input);
        assert_eq!(eax, expected_eax, "vector {index}, EAX");
        assert_eq!(input, expected, "vector {index}, packet");
    }
}

#[test]
fn variation_rng_matches_captured_gog_packets() {
    check_capture(selector_rows(), call_rng_selector);
}

#[test]
fn acknowledgement_size_matches_captured_gog_packets() {
    check_capture(size_rows(), call_acknowledgement);
}

#[test]
#[ignore = "requires the GOG DLL and 32-bit Windows PowerShell"]
fn compare_gog_variation_and_acknowledgement() {
    let inputs: Vec<_> = selector_rows().map(|(input, _)| input).collect();
    compare_abi(
        "iron3d.dll",
        SELECTOR_RVA,
        VTABLE_RVA,
        "variation",
        &inputs,
        call_rng_selector,
    );

    let inputs: Vec<_> = size_rows().map(|(input, _)| input).collect();
    compare_abi(
        "iron3d.dll",
        SIZE_SELECTOR_RVA,
        VTABLE_RVA,
        "variation",
        &inputs,
        call_acknowledgement,
    );
}

#[test]
#[ignore = "requires the GOG DLL and 32-bit Windows PowerShell"]
fn compare_gog_size_selector_with_synthetic_trees() {
    let cases = NATIVE_SIZE_CASES.map(|((previous, bank, size, key, count), recorded)| {
        (packet(SEED, previous, bank, size, key, count), recorded)
    });
    let inputs = cases.each_ref().map(|(input, _)| input.clone());
    compare_abi(
        "iron3d.dll",
        SIZE_SELECTOR_RVA,
        VTABLE_RVA,
        "variation",
        &inputs,
        |bytes| {
            let (_, recorded) = cases
                .iter()
                .find(|(input, _)| bytes == input.as_slice())
                .expect("recorded native input");
            write_recorded(bytes, *recorded)
        },
    );
}
