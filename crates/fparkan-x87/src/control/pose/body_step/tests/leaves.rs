use super::*;

const REQUEST: usize = 128;
const RESPONSE: usize = 124;

fn evaluate(request: &[u8]) -> [u8; RESPONSE] {
    assert_eq!(request.len(), REQUEST);
    let mut stack = read_stack(request, 20);
    let mut vector = [0; 3];
    match word(request, 0) {
        0x62e0 => vector = absolute_vector_62e0(words(request, 4), &mut stack),
        0x1af0 => maximum_component_1af0(words(request, 4), &mut stack),
        leaf => panic!("unknown Control leaf {leaf:x}"),
    }
    let mut out = [0; RESPONSE];
    put_words(&mut out, 0, &vector);
    put_words(&mut out, 12, &[word(request, 16)]);
    put_stack(&mut out, 16, &stack);
    out
}

fn packet(leaf: u32, vector: [u32; 3], stack: &X87Stack, mxcsr: u32) -> Vec<u8> {
    let mut packet = vec![0; REQUEST + RESPONSE];
    put_words(&mut packet, 0, &[leaf]);
    put_words(&mut packet, 4, &vector);
    put_words(&mut packet, 16, &[mxcsr]);
    put_stack(&mut packet, 20, stack);
    packet
}

#[test]
fn fixed_absolute_and_maximum_match_native() {
    // The output is the vector for 0x62e0 and the 80-bit ST(0) for 0x1af0.
    let cases = [
        (
            0x62e0,
            [0xbf80_0000, 0x8000_0000, 0x3f80_0000],
            [0x3f80_0000, 0x8000_0000, 0x3f80_0000],
            0x0100,
            0xffff,
            [0; 10],
        ),
        (
            0x62e0,
            [0x7f81_2345, 0xff81_2345, 0x7fc1_2345],
            [0xffc1_2345, 0x7fc1_2345, 0xffc1_2345],
            0x4501,
            0xffff,
            [0; 10],
        ),
        (
            0x62e0,
            [1, 0x8000_0001, 0x7f80_0000],
            [1, 1, 0x7f80_0000],
            0x0002,
            0xffff,
            [0; 10],
        ),
        (
            0x62e0,
            [0x8000_0000, 0xff80_0000, 0xffc5_4321],
            [0x8000_0000, 0x7f80_0000, 0x7fc5_4321],
            0x4001,
            0xffff,
            [0; 10],
        ),
        (
            0x1af0,
            [0x3f80_0000, 0x4000_0000, 0x4040_0000],
            [0; 3],
            0x3900,
            0x3fff,
            [0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0x40],
        ),
        (
            0x1af0,
            [0x8000_0000, 0, 0x8000_0000],
            [0; 3],
            0x7800,
            0x7fff,
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0x80],
        ),
        (
            0x1af0,
            [0x7fc1_2345, 0x3f80_0000, 0x7f81_2345],
            [0; 3],
            0x7d01,
            0xbfff,
            [0, 0, 0, 0, 0, 0x45, 0x23, 0xc1, 0xff, 0x7f],
        ),
        (
            0x1af0,
            [0x4000_0000, 0x7fc1_2345, 0x3f80_0000],
            [0; 3],
            0x7d01,
            0x3fff,
            [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f],
        ),
        (
            0x1af0,
            [0x7f80_0000, 0xff80_0000, 0x7f7f_ffff],
            [0; 3],
            0x3800,
            0xbfff,
            [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x7f],
        ),
    ];
    for (leaf, vector, expected, status, tags, st0) in cases {
        let input = packet(leaf, vector, &X87Stack::EMPTY, 0x1f80);
        let out = evaluate(&input[..REQUEST]);
        let stack = read_stack(&out, 16);
        assert_eq!(words::<3>(&out, 0), expected, "leaf {leaf:x} {vector:x?}");
        assert_eq!(
            (stack.status, stack.tags, stack.st[0]),
            (status, tags, st0),
            "leaf {leaf:x} {vector:x?}"
        );
    }
}

fn word_strategy() -> BoxedStrategy<u32> {
    prop_oneof![
        4 => any::<u32>(),
        3 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
            0x3f80_0000, 0xbf80_0000, 0x7f80_0000, 0xff80_0000,
            0x7fc1_2345, 0xffc1_2345, 0x7f81_2345, 0xff81_2345,
        ]),
    ]
    .boxed()
}

#[test]
#[ignore = "requires the 32-bit control-body-step.exe and GOG DLLs"]
fn generated_leaves_match_original() {
    for leaf in [0x62e0_u32, 0x1af0] {
        property::compare(
            &format!("Control.dll RVA {leaf:#x}"),
            property::seed(u64::from(leaf)),
            1024,
            (
                proptest::array::uniform3(word_strategy()),
                any::<u16>(),
                0_u32..64,
            ),
            |(vector, status, csr)| {
                let stack = X87Stack {
                    status: status & 0x473f,
                    ..X87Stack::EMPTY
                };
                packet(leaf, vector, &stack, 0x1f80 | csr)
            },
            |inputs| {
                let mut command = oracle_command();
                command.arg("--leaves");
                oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
            },
            |packet| {
                let out = evaluate(&packet[..REQUEST]);
                packet[REQUEST..].copy_from_slice(&out);
                0
            },
        );
    }
}
