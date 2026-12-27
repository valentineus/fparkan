use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const OWNER_WORDS: usize = 0x670 / 4;
const OPERATIONS: usize = 8;
const REQUEST: usize = (OWNER_WORDS + 1 + 2 * OPERATIONS) * 4;
const RESPONSE: usize = (OWNER_WORDS + OPERATIONS) * 4;
const OWNER_TOKEN: u32 = 0x1000_0000;
const EDGES: [u32; 10] = [
    0,
    1,
    0xfffd,
    DEPLETION_SELECTOR,
    INITIAL_SELECTOR,
    0x0001_fffe,
    0xffff_fffe,
    u32::MAX,
    0x8000_0000,
    0x1234_5678,
];

struct Image([u32; OWNER_WORDS]);

impl DamageSelectorOwner for Image {
    fn damage_selector_word(&self) -> u32 {
        self.0[0x550 / 4]
    }

    fn damage_selector_word_mut(&mut self) -> &mut u32 {
        &mut self.0[0x550 / 4]
    }
}

#[derive(Clone, Debug)]
struct Scenario {
    seed: u32,
    initial: u32,
    // 0 reads, 1 writes, 2 reads through a secondary interface (value selects its table).
    operations: Vec<(u32, u32)>,
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn packet(scenario: Scenario) -> Vec<u8> {
    assert!(scenario.operations.len() <= OPERATIONS);
    let mut bytes = vec![0; REQUEST + RESPONSE];
    let mut value = scenario.seed;
    for i in 0..OWNER_WORDS {
        value = value.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        put(&mut bytes, i * 4, value);
    }
    put(&mut bytes, 0x550, scenario.initial);
    put(
        &mut bytes,
        OWNER_WORDS * 4,
        scenario.operations.len() as u32,
    );
    for (i, (operation, value)) in scenario.operations.into_iter().enumerate() {
        put(&mut bytes, OWNER_WORDS * 4 + 4 + i * 8, operation);
        put(&mut bytes, OWNER_WORDS * 4 + 8 + i * 8, value);
    }
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let mut image = Image(std::array::from_fn(|i| word(bytes, i * 4)));
    let count = word(bytes, OWNER_WORDS * 4) as usize;
    assert!(count <= OPERATIONS);
    let mut results = [0; OPERATIONS];
    for (i, result) in results.iter_mut().enumerate().take(count) {
        let operation = word(bytes, OWNER_WORDS * 4 + 4 + i * 8);
        let value = word(bytes, OWNER_WORDS * 4 + 8 + i * 8);
        *result = match operation {
            0 => read_damage_selector_8800(&image),
            1 => {
                let address = std::ptr::from_mut(&mut image);
                let returned = write_damage_selector_8810(&mut image, value);
                assert!(std::ptr::eq(returned, address));
                OWNER_TOKEN
            }
            2 => {
                assert!(value < 3);
                read_damage_selector_87f0(&image)
            }
            _ => panic!("invalid operation"),
        };
    }
    let out = &mut bytes[REQUEST..];
    for (i, value) in image.0.into_iter().chain(results).enumerate() {
        put(out, i * 4, value);
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_DAMAGE_SELECTOR_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-damage-selector.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn fixed() -> Vec<Vec<u8>> {
    EDGES
        .into_iter()
        .flat_map(|initial| {
            EDGES.into_iter().map(move |value| {
                packet(Scenario {
                    seed: initial ^ value,
                    initial,
                    operations: vec![
                        (0, 0),
                        (1, value),
                        (2, 0),
                        (2, 1),
                        (2, 2),
                        (1, initial),
                        (0, 0),
                        (2, 2),
                    ],
                })
            })
        })
        .collect()
}

#[test]
fn reads_and_writes_full_words_on_the_same_owner() {
    for initial in EDGES {
        let mut image = Image([0xa5a5_5a5a; OWNER_WORDS]);
        image.0[0x54c / 4] = !initial;
        image.0[0x550 / 4] = initial;
        assert_eq!(read_damage_selector_87f0(&image), initial);
        assert_eq!(read_damage_selector_8800(&image), initial);
        let before = image.0;
        for value in EDGES {
            let address = std::ptr::from_mut(&mut image);
            assert!(std::ptr::eq(
                write_damage_selector_8810(&mut image, value),
                address
            ));
            assert_eq!(read_damage_selector_8800(&image), value);
            assert_eq!(read_damage_selector_87f0(&image), value);
            for (i, word) in image.0.iter().enumerate() {
                assert_eq!(*word, if i == 0x550 / 4 { value } else { before[i] });
            }
        }
    }
}

#[test]
#[ignore = "requires the SHA-checked x86 Control.dll oracle"]
fn native_get_set_and_complete_owner() {
    let inputs = fixed();
    for (input, (_, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), 0);
        assert_eq!(actual, expected);
    }
}

fn selector_values() -> impl Strategy<Value = u32> {
    prop_oneof![4 => proptest::sample::select(EDGES.to_vec()), 6 => any::<u32>()]
}

#[test]
#[ignore = "requires the SHA-checked x86 Control.dll oracle"]
fn native_correlated_sequences() {
    let operation = prop_oneof![
        Just((0, 0)),
        selector_values().prop_map(|value| (1, value)),
        (0u32..3).prop_map(|table| (2, table)),
    ];
    let strategy = (
        any::<u32>(),
        selector_values(),
        proptest::collection::vec(operation, 1..=OPERATIONS),
    )
        .prop_map(|(seed, initial, operations)| Scenario {
            seed,
            initial,
            operations,
        });
    property::compare(
        "Control.dll +0x87f0/+0x8800/+0x8810",
        property::seed(0x8800_8810),
        1024,
        strategy,
        packet,
        original,
        run,
    );
}
