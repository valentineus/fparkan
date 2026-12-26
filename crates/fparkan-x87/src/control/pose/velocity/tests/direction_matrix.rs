use super::*;

const REQUEST: usize = 168;
const RESPONSE: usize = 364;

fn evaluate(input: &[u8]) -> Vec<u8> {
    assert_eq!(input.len(), REQUEST);
    let matrix = words::<16>(input, 0);
    let vector = words::<3>(input, 64);
    let mxcsr = word(input, 76);
    let offset = 16 - word(input, 164) as usize;
    assert!(matches!(offset, 4 | 8 | 12 | 16));
    let mut stack = X87Stack {
        status: short(input, 80),
        tags: short(input, 82),
        st: std::array::from_fn(|i| input[84 + 10 * i..94 + 10 * i].try_into().unwrap()),
    };
    let initial_stack = stack;
    #[repr(align(16))]
    struct Storage([u8; 104]);
    let mut storage = Storage([0xa5; 104]);
    let start = 16 - offset;
    let frame: &mut [u8; 92] = (&mut storage.0[start..start + 92]).try_into().unwrap();
    let address = frame.as_ptr();
    let object = copy_matrix_16000(frame, &matrix);
    assert_eq!(object.as_ptr(), address);
    assert_eq!(word(object, 0), offset as u32);
    for (bytes, value) in object[offset..offset + 64].chunks_exact(4).zip(matrix) {
        assert_eq!(bytes, value.to_le_bytes());
    }
    let mut out = Vec::with_capacity(RESPONSE);
    out.extend_from_slice(&object[..80]);
    put_words(&mut out, &[1, mxcsr]);
    put_fp(&mut out, &initial_stack);
    let result = transform_direction_16020(object, vector, &mut stack);
    assert_eq!(&object[..80], &out[..80]);
    out.extend_from_slice(&object[..80]);
    put_words(&mut out, &result);
    put_words(&mut out, &[1, mxcsr]);
    put_fp(&mut out, &stack);
    assert_eq!(out.len(), RESPONSE);
    out
}

fn packet(
    matrix: [u32; 16],
    vector: [u32; 3],
    offset: u32,
    stack: X87Stack,
    mxcsr: u32,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(REQUEST + RESPONSE);
    put_words(&mut out, &matrix);
    put_words(&mut out, &vector);
    put_words(&mut out, &[mxcsr]);
    out.extend_from_slice(&stack.status.to_le_bytes());
    out.extend_from_slice(&stack.tags.to_le_bytes());
    out.extend_from_slice(stack.st.as_flattened());
    put_words(&mut out, &[offset]);
    assert_eq!(out.len(), REQUEST);
    out.resize(REQUEST + RESPONSE, 0);
    out
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let mut command = oracle_command();
    command.arg("--direction-matrix");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn run(packet: &mut [u8]) -> u32 {
    let out = evaluate(&packet[..REQUEST]);
    packet[REQUEST..].copy_from_slice(&out);
    0
}

fn identity() -> [u32; 16] {
    std::array::from_fn(|i| if i % 5 == 0 { 0x3f80_0000 } else { 0 })
}

#[test]
fn fixed_direction_copy_and_transform() {
    for offset in [0, 4, 8, 12] {
        let input = packet(
            identity(),
            [0x3f80_0000, 0x4000_0000, 0x4040_0000],
            offset,
            X87Stack::EMPTY,
            0x1f80,
        );
        let out = evaluate(&input[..REQUEST]);
        assert_eq!(word(&out, 0), 16 - offset);
        assert_eq!(word(&out, 80), 1);
        assert_eq!(
            words::<3>(&out, 256),
            [0x3f80_0000, 0x4000_0000, 0x4040_0000]
        );
        assert_eq!(word(&out, 268), 1);
    }
}

#[test]
fn fixed_direction_mixed_and_special_bits() {
    let mixed = std::array::from_fn(|i| ((i + 1) as f32).to_bits());
    let cases = [
        (
            mixed,
            [0x3f80_0000, 0xc000_0000, 0x3f00_0000],
            0,
            X87Stack::EMPTY,
            0x1f80,
            [0xbfc0_0000, 0xc060_0000, 0xc0b0_0000],
            "7f000000ffff00000000000000000000\
             000000000000000000c0ffbf00000000\
             000000c002c000000000000000e001c0\
             00000000000000b00140000000000000\
             00e000c000000000000000a003c00000\
             0000000000b001c0",
        ),
        (
            {
                let mut m = identity();
                m[..3].copy_from_slice(&[0x7f81_2345, 0xff80_0000, 0x7fc1_2345]);
                m
            },
            [0x8000_0000, 0x7f80_0000, 1],
            12,
            {
                let mut stack = X87Stack::EMPTY;
                stack.status = 0x3821;
                stack.tags = 0x3fff;
                stack.st[0][7..].copy_from_slice(&[0x80, 0xff, 0x3f]);
                stack
            },
            0x1fa1,
            [0x7fc1_2345, 0x7f80_0000, 0xffc0_0000],
            "7f002338ff3f00000000000000000080\
             ff3f00000000004523c1ff7f00000000\
             00000080ff7f0000000000000080ff7f\
             00000000000000806a3f000000000000\
             0080ff7f00000000000000c0ffff0000\
             0000000000c0ffff",
        ),
    ];
    for (matrix, vector, offset, stack, csr, result, fp) in cases {
        let input = packet(matrix, vector, offset, stack, csr);
        let out = evaluate(&input[..REQUEST]);
        assert_eq!(words::<3>(&out, 256), result);
        assert_eq!(word(&out, 272), csr);
        assert_eq!(
            &out[276..],
            unhex(&fp.split_whitespace().collect::<String>())
        );
    }
}

#[test]
#[ignore = "requires the 32-bit control-body-velocity.exe and GOG DLLs"]
fn direction_matrix_matches_original() {
    let float_word = prop_oneof![
        4 => any::<u32>(),
        3 => any::<u32>().prop_map(|x| (x & 0x807f_ffff) | 0x3f00_0000),
        3 => proptest::sample::select(vec![0, 0x8000_0000, 1, 0x8000_0001, 0x3f80_0000,
            0xbf80_0000, 0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0x7f81_2345]),
    ];
    for seed in [property::seed(0x16000), property::seed(0x16020)] {
        property::compare(
            "Control.dll RVA 0x16000 and 0x16020",
            seed,
            1024,
            (
                proptest::array::uniform16(float_word.clone()),
                proptest::array::uniform3(float_word.clone()),
                0_u32..4,
                any::<u16>(),
                any::<bool>(),
                0_u32..64,
            ),
            |(matrix, vector, offset, status, occupied, csr)| {
                let mut stack = X87Stack::EMPTY;
                if occupied {
                    stack.tags = 0x3fff;
                    stack.st[0] = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f];
                }
                stack.status = (status & 0x473f) | if occupied { 0x3800 } else { 0 };
                packet(matrix, vector, offset * 4, stack, 0x1f80 | csr)
            },
            original,
            run,
        );
    }
}
