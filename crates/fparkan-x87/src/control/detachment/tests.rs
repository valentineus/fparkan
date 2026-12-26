use super::*;

// Request: kind, column, destination, SW/TW, 80 register bytes, 32 memory words.
// Matrix starts at memory[8]. Reply: destination, SW/TW, registers, whole memory.
const REQUEST: usize = 224;
const RESPONSE: usize = 216;
const MATRIX: usize = 8;

#[derive(Clone, Debug)]
struct Case {
    pairwise: bool,
    column: usize,
    destination: usize,
    stack: X87Stack,
    memory: [u32; 32],
}

// Valid 80-bit encodings, including signed zero, infinity and a quiet NaN.
const REALS: [([u8; 10], u16); 5] = [
    ([0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f], 0),
    ([0, 0, 0, 0, 0, 0, 0, 0x80, 0, 0xc0], 0),
    ([0, 0, 0, 0, 0, 0, 0, 0, 0, 0x80], 1),
    ([0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x7f], 2),
    ([0x45, 0x23, 1, 0, 0, 0, 0, 0xc0, 0xff, 0x7f], 2),
];

fn initial_stack(depth: usize, top: usize, pattern: usize, flags: u16) -> X87Stack {
    assert!(depth <= 5 && top < 8);
    let mut stack = X87Stack {
        status: ((top as u16) << 11) | (flags & 0x473f),
        ..X87Stack::EMPTY
    };
    for i in 0..8 {
        let (value, tag) = REALS[(pattern + i) % REALS.len()];
        stack.st[i] = value;
        if i < depth {
            let shift = 2 * ((top + i) & 7);
            stack.tags = (stack.tags & !(3 << shift)) | (tag << shift);
        }
    }
    stack
}

impl Case {
    fn new(column: usize, destination: usize, stack: X87Stack) -> Self {
        Self {
            pairwise: false,
            column,
            destination,
            stack,
            memory: std::array::from_fn(|i| {
                (0x3e00_0000u32).wrapping_add((i as u32) * 0x0008_4321)
            }),
        }
    }

    fn packet(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(REQUEST + RESPONSE);
        for word in [
            u32::from(self.pairwise),
            self.column as u32,
            self.destination as u32,
        ] {
            bytes.extend(word.to_le_bytes());
        }
        bytes.extend(self.stack.status.to_le_bytes());
        bytes.extend(self.stack.tags.to_le_bytes());
        bytes.extend(self.stack.st.iter().flatten());
        bytes.extend(self.memory.iter().flat_map(|w| w.to_le_bytes()));
        assert_eq!(bytes.len(), REQUEST);
        bytes.resize(REQUEST + RESPONSE, 0);
        bytes
    }
}

// Terrain.dll RVA 0x578d0 interleaves each load and store.
fn pairwise_578d0(stack: &mut X87Stack, memory: &mut [u32; 32], column: usize, dst: usize) {
    for row in 0..3 {
        stack.fld_m32(memory[MATRIX + row * 4 + column]);
        memory[dst + row] = stack.fstp_m32();
    }
}

fn run_packet(packet: &mut [u8]) -> u32 {
    let word = |i: usize| u32::from_le_bytes(packet[i * 4..i * 4 + 4].try_into().unwrap());
    let (kind, column, dst) = (word(0), word(1) as usize, word(2) as usize);
    assert!(kind <= 1 && column < 4 && dst <= 29);
    let mut stack = X87Stack {
        status: u16::from_le_bytes(packet[12..14].try_into().unwrap()),
        tags: u16::from_le_bytes(packet[14..16].try_into().unwrap()),
        ..X87Stack::EMPTY
    };
    stack.st.as_flattened_mut().copy_from_slice(&packet[16..96]);
    let mut memory = std::array::from_fn(|i| word(24 + i));
    if kind == 0 {
        let matrix: &[u32; 16] = memory[MATRIX..MATRIX + 16].try_into().unwrap();
        let result = matrix_column_d500(&mut stack, matrix, column);
        memory[dst..dst + 3].copy_from_slice(&result);
    } else {
        pairwise_578d0(&mut stack, &mut memory, column, dst);
    }
    let response = &mut packet[REQUEST..];
    response[..4].copy_from_slice(&(dst as u32).to_le_bytes());
    response[4..6].copy_from_slice(&stack.status.to_le_bytes());
    response[6..8].copy_from_slice(&stack.tags.to_le_bytes());
    response[8..88].copy_from_slice(stack.st.as_flattened());
    for (out, value) in response[88..].chunks_exact_mut(4).zip(memory) {
        out.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let mut command = std::process::Command::new(
        std::env::var_os("FPARKAN_CONTROL_DETACHMENT_ORACLE").expect("set native oracle path"),
    );
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    command.arg(std::path::Path::new(&root).join("AniMesh.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn recorded_matrices() -> [[u32; 16]; 2] {
    // observed-products.txt, AutoDemo 0.1.0.root words 1..16 and
    // 0.1.2.local words 33..48, nodes-20261226-070827-004.
    [
        [
            0xbedc2eda, 0x3f671e64, 0, 0x43d10d64, 0xbf671e64, 0xbedc2eda, 0, 0x44335b6f, 0, 0,
            0x3f800000, 0x4043a24c, 0, 0, 0, 0x3f800000,
        ],
        [
            0x3f800000, 0, 0x80000000, 0xbfa29ad4, 0, 0x3f7a4d47, 0xbe56d88e, 0xbdfaf065, 0,
            0x3e56d88e, 0x3f7a4d47, 0x3e4db70a, 0, 0, 0, 0x3f800000,
        ],
    ]
}

#[test]
fn recorded_columns_and_overlapping_destinations() {
    for matrix in recorded_matrices() {
        for column in 0..4 {
            let mut stack = X87Stack::EMPTY;
            let result = matrix_column_d500(&mut stack, &matrix, column);
            assert_eq!(
                result,
                [matrix[column], matrix[4 + column], matrix[8 + column]]
            );
            assert_eq!(stack.tags, 0xffff);
            assert_eq!(stack.status & 0x3800, 0);
            for dst in 0..=29 {
                let mut case = Case::new(column, dst, X87Stack::EMPTY);
                case.memory[MATRIX..MATRIX + 16].copy_from_slice(&matrix);
                let mut packet = case.packet();
                run_packet(&mut packet);
                let output: Vec<_> = packet[REQUEST + 88..]
                    .chunks_exact(4)
                    .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                    .collect();
                let mut expected = case.memory;
                expected[dst..dst + 3].copy_from_slice(&result);
                assert_eq!(output, expected);
            }
        }
    }
}

#[test]
fn pairwise_transfer_has_different_residue() {
    let mut grouped = X87Stack::EMPTY;
    let mut pairwise = X87Stack::EMPTY;
    let mut memory = Case::new(0, 0, X87Stack::EMPTY).memory;
    let matrix: &[u32; 16] = memory[MATRIX..MATRIX + 16].try_into().unwrap();
    let result = matrix_column_d500(&mut grouped, matrix, 0);
    pairwise_578d0(&mut pairwise, &mut memory, 0, 0);
    assert_eq!(result, memory[..3]);
    assert_eq!(grouped.tags, pairwise.tags);
    assert_ne!(grouped.st, pairwise.st);
}

#[test]
fn pairwise_transfer_observes_overlapping_stores() {
    let mut a = Case::new(0, 12, X87Stack::EMPTY).packet();
    let mut b = a.clone();
    b[..4].copy_from_slice(&1u32.to_le_bytes());
    run_packet(&mut a);
    run_packet(&mut b);
    assert_ne!(&a[REQUEST + 88..], &b[REQUEST + 88..]);
}

#[test]
fn invalid_column_leaves_stack_unchanged() {
    let mut stack = X87Stack::EMPTY;
    let before = stack;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        matrix_column_d500(&mut stack, &[0; 16], 4)
    }));
    assert!(result.is_err());
    assert_eq!(stack, before);
}

#[test]
#[ignore = "requires the x86 GOG control_detachment oracle"]
fn native_vectors() {
    let mut cases = Vec::new();
    for column in 0..4 {
        for dst in 0..=29 {
            for depth in 0..=5 {
                let stack = initial_stack(depth, (dst + column) & 7, dst + depth, 0x4221);
                cases.push(Case::new(column, dst, stack));
            }
            let mut pairwise = Case::new(column, dst, X87Stack::EMPTY);
            pairwise.pairwise = true;
            cases.push(pairwise);
        }
    }
    for matrix in recorded_matrices() {
        for column in 0..4 {
            let mut case = Case::new(column, 8 + column, X87Stack::EMPTY);
            case.memory[MATRIX..MATRIX + 16].copy_from_slice(&matrix);
            cases.push(case);
        }
    }
    let special = [
        0,
        0x8000_0000,
        1,
        0x8000_0001,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0x7f81_2345,
        0xffc5_4321,
        0xff81_2345,
    ];
    for column in 0..4 {
        for (i, value) in special.into_iter().enumerate() {
            let mut case = Case::new(column, 8 + column, initial_stack(5, i & 7, i, 0));
            case.memory[MATRIX + column] = value;
            case.memory[MATRIX + 4 + column] = special[(i + 1) % special.len()];
            case.memory[MATRIX + 8 + column] = special[(i + 2) % special.len()];
            cases.push(case);
        }
    }
    let inputs: Vec<_> = cases.iter().map(Case::packet).collect();
    let results = original(&inputs);
    for (case, (input, (eax, expected))) in cases.iter().zip(inputs.iter().zip(results)) {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), eax);
        let difference = actual.iter().zip(&expected).position(|(a, b)| a != b);
        assert_eq!(
            difference, None,
            "{case:?}: first differing byte {difference:?}"
        );
    }
}

fn cases_strategy() -> impl proptest::strategy::Strategy<Value = Case> {
    use proptest::prelude::*;
    let word = prop_oneof![
        6 => any::<u32>(),
        1 => Just(0),
        1 => Just(0x8000_0000),
        1 => Just(1),
        1 => Just(0x8000_0001),
        1 => Just(0x7f80_0000),
        1 => Just(0xff80_0000),
        1 => Just(0x7fc1_2345),
        1 => Just(0x7f81_2345),
    ];
    (
        0usize..4,
        prop_oneof![0usize..30, 8usize..24],
        0usize..=5,
        0usize..8,
        0usize..5,
        any::<u16>(),
        prop::collection::vec(word, 32),
    )
        .prop_map(
            |(column, destination, depth, top, pattern, flags, memory)| Case {
                pairwise: false,
                column,
                destination,
                stack: initial_stack(depth, top, pattern, flags),
                memory: memory.try_into().unwrap(),
            },
        )
}

#[test]
#[ignore = "requires the x86 GOG control_detachment oracle"]
fn native_properties() {
    crate::property::compare(
        "Control.dll RVA 0xd500 / AniMesh.dll 0xb600 / Terrain.dll 0x19650 / Effect.dll 0x31b0",
        crate::property::seed(0xd500),
        1024,
        cases_strategy(),
        |case| case.packet(),
        original,
        run_packet,
    );
}
