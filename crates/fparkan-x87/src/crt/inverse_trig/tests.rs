use super::*;

#[test]
fn asin_native_vectors() {
    let vectors = "\
00000000 00000000000000000000 3800 55555555
80000000 00000000000000000080 3800 55555555
3f000000 00e0cdcce2910a86fe3f 3820 55555555
bf000000 00e0cdcce2910a86febf 3820 55555555
3eaaaaab 00701097681bffadfd3f 3820 55555555
3f400000 0068dc25e9981ad9fe3f 3820 55555555
bf400000 0068dc25e9981ad9febf 3820 55555555
3f7fffff 0050a3ed528a04c9ff3f 3820 55555555
bf7fffff 0050a3ed528a04c9ffbf 3820 55555555
3f800000 35c26821a2da0fc9ff3f 3800 55555555
bf800000 35c26821a2da0fc9ffbf 3800 55555555
3f800001 00000000000000c0ffff 3801 00000021
bf800001 00000000000000c0ffff 3801 00000021
7f800000 00000000000000c0ffff 3801 00000021
ff800000 00000000000000c0ffff 3801 00000021
7fc12345 00000000004523c1ff7f 3800 00000021
ffc12345 00000000004523c1ffff 3800 00000021
";
    assert_eq!(vectors.lines().count(), 17);
    for row in vectors.lines() {
        let fields: Vec<_> = row.split_whitespace().collect();
        let word = |column| u32::from_str_radix(fields[column], 16).unwrap();
        let expected: crate::Real =
            std::array::from_fn(|i| u8::from_str_radix(&fields[1][i * 2..i * 2 + 2], 16).unwrap());
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0x4000_0000);
        let lower = stack.st[0];
        stack.fld_m32(word(0));
        let mut errno = 0x5555_5555;
        ci_asin(&mut stack, &mut errno);
        assert_eq!(stack.st[0], expected, "{row}");
        assert_eq!(stack.st[1], lower, "{row}");
        assert_eq!(u32::from(stack.status), word(2) - 0x0800, "{row}");
        assert_eq!(errno, word(3), "{row}");
    }
}

#[test]
fn acos_native_vectors() {
    let vectors = "\
0 3f000000 00d001bbb0910a86ff3f 3820 55555555
0 bf000000 00d8e7c3c9910a860040 3820 55555555
0 3eaaaaab 00a8a4fbc713909dff3f 3820 55555555
0 3f7fffff 00c8fb563cf304b5f33f 3820 55555555
0 bf7fffff 000886877a320ac90040 3820 55555555
0 3f800000 00000000000000000000 3800 55555555
0 bf800000 35c26821a2da0fc90040 3800 55555555
0 3f800001 00000000000000c0ffff 3801 00000021
0 bf800001 00000000000000c0ffff 3801 00000021
0 00000000 00c06821a2da0fc9ff3f 3820 55555555
0 80000000 00c06821a2da0fc9ff3f 3820 55555555
0 00000001 00c06821a2da0fc9ff3f 3822 55555555
0 7f7fffff 00000000000000c0ffff 3801 00000021
0 7f800000 00000000000000c0ffff 3801 00000021
0 ff800000 00000000000000c0ffff 3801 00000021
0 7fc12345 00000000004523c1ff7f 3800 00000021
0 ff812345 00000000004523c1ffff 3801 00000021
1 bf800000 00c06821a2da0fc90040 3820 55555555
1 3f800000 00000000000000000000 3820 55555555
";
    let mut count = 0;
    for row in vectors.lines() {
        let fields: Vec<_> = row.split_whitespace().collect();
        let word = |column| u32::from_str_radix(fields[column], 16).unwrap();
        let expected: crate::Real =
            std::array::from_fn(|i| u8::from_str_radix(&fields[2][i * 2..i * 2 + 2], 16).unwrap());
        let mut stack = X87Stack::EMPTY;
        if word(0) != 0 {
            stack.status = 0x20;
        }
        stack.fld_m32(word(1));
        let mut errno = 0x55555555;
        ci_acos(&mut stack, &mut errno);
        assert_eq!(stack.st[0], expected, "{row}");
        assert_eq!(u32::from(stack.status), word(3), "{row}");
        assert_eq!(errno, word(4), "{row}");

        // The same operation leaves a live lower register intact.
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0x40000000);
        let lower = stack.st[0];
        if word(0) != 0 {
            stack.status |= 0x20;
        }
        stack.fld_m32(word(1));
        errno = 0x55555555;
        ci_acos(&mut stack, &mut errno);
        assert_eq!(stack.st[0], expected, "{row}");
        assert_eq!(stack.st[1], lower, "{row}");
        assert_eq!(u32::from(stack.status), word(3) - 0x0800, "{row}");
        assert_eq!(errno, word(4), "{row}");
        count += 1;
    }
    assert_eq!(count, 19);
}

// The oracle accepts raw logical ST bytes and a physical tag word. Construct
// the same finite set as control_asin.cpp, including occupied lower registers.
fn native_cases() -> Vec<(Operation, u16, u32, X87Stack)> {
    let values: [(u16, u64); 16] = [
        (0, 0),
        (0, 1),
        (0, 0x7fff_ffff_ffff_ffff),
        (1, 0x8000_0000_0000_0000),
        (0x3bcd, 0x8000_0000_0000_0000),
        (0x3ffe, 0x8000_0000_0000_0000),
        (0x3ffe, 0xc000_0000_0000_0000),
        (0x3ffe, 0xffff_ffff_ffff_f800),
        (0x3ffe, 0xffff_ffff_ffff_ffff),
        (0x3fff, 0x8000_0000_0000_0000),
        (0x3fff, 0x8000_0000_0000_0001),
        (0x3fff, 0x8000_0000_0000_0800),
        (0x4000, 0x8000_0000_0000_0000),
        (0x7fff, 0x8000_0000_0000_0000),
        (0x7fff, 0xc000_0000_0000_0123),
        (0x7fff, 0x8000_0000_0000_0123),
    ];
    let mxcsrs = [0x1f80, 0x1fbf, 0x3f80, 0x5f80, 0x7f80, 0x9f80];
    let mut cases = Vec::new();
    for op in [Operation::Asin, Operation::Acos] {
        for pc in [0, 0x200, 0x300] {
            for rc in 0..4 {
                for depth in 1..=3 {
                    for sticky in 0..2 {
                        for (index, &(exp, sig)) in values.iter().enumerate() {
                            for sign in 0..2 {
                                let top = (index + depth * 3 + sign) & 7;
                                let mut stack = X87Stack::EMPTY;
                                stack.status =
                                    ((top << 11) | (sticky * 0x20) | ((index & 1) * 0x4500)) as u16;
                                for i in 0..depth {
                                    let (exponent, significand) = match i {
                                        0 => (exp | ((sign as u16) << 15), sig),
                                        1 => (0x3ffe, 0xa000_0000_0000_0000),
                                        _ => (0xbffe, 0xc000_0000_0000_0000),
                                    };
                                    stack.st[i][..8].copy_from_slice(&significand.to_le_bytes());
                                    stack.st[i][8..].copy_from_slice(&exponent.to_le_bytes());
                                    let tag = if i != 0 {
                                        0
                                    } else if exp == 0 {
                                        if sig == 0 {
                                            1
                                        } else {
                                            2
                                        }
                                    } else if exp == 0x7fff {
                                        2
                                    } else {
                                        0
                                    };
                                    let shift = 2 * ((top + i) & 7);
                                    stack.tags = (stack.tags & !(3 << shift)) | (tag << shift);
                                }
                                let mxcsr = mxcsrs[(index + depth + sticky + sign) % mxcsrs.len()];
                                cases.push((op, 0x7f | pc | (rc << 10), mxcsr, stack));
                            }
                        }
                    }
                }
            }
        }
    }
    cases
}

fn read_state(bytes: &[u8]) -> (u16, X87Stack) {
    let word = |at| u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap());
    let mut stack = X87Stack::EMPTY;
    stack.status = word(2);
    stack.tags = word(4);
    for (i, value) in stack.st.iter_mut().enumerate() {
        value.copy_from_slice(&bytes[8 + i * 10..18 + i * 10]);
    }
    (word(0), stack)
}

fn request(op: Operation, cw: u16, mxcsr: u32, stack: X87Stack) -> Vec<u8> {
    let kind = match op {
        Operation::Asin => 0_u32,
        Operation::Acos => 1,
    };
    let mut packet = Vec::with_capacity(300);
    for word in [kind, u32::from(cw), 0x1122_3344] {
        packet.extend_from_slice(&word.to_le_bytes());
    }
    packet.extend_from_slice(&stack.status.to_le_bytes());
    packet.extend_from_slice(&stack.tags.to_le_bytes());
    packet.extend_from_slice(&mxcsr.to_le_bytes());
    for value in stack.st {
        packet.extend_from_slice(&value);
    }
    assert_eq!(packet.len(), 100);
    packet.resize(300, 0);
    packet
}

fn write_state(bytes: &mut [u8], control: u16, stack: X87Stack) {
    bytes[..2].copy_from_slice(&control.to_le_bytes());
    bytes[2..4].copy_from_slice(&stack.status.to_le_bytes());
    bytes[4..6].copy_from_slice(&stack.tags.to_le_bytes());
    bytes[6..8].fill(0);
    for (i, value) in stack.st.iter().enumerate() {
        bytes[8 + i * 10..18 + i * 10].copy_from_slice(value);
    }
}

fn rust_packet(packet: &mut [u8]) -> u32 {
    let word = |at| u32::from_le_bytes(packet[at..at + 4].try_into().unwrap());
    let op = match word(0) {
        0 => Operation::Asin,
        1 => Operation::Acos,
        _ => panic!("operation"),
    };
    let mut control = word(4) as u16;
    let seed = word(8);
    let mxcsr = word(16);
    let mut stack = X87Stack::EMPTY;
    stack.status = u16::from_le_bytes(packet[12..14].try_into().unwrap());
    stack.tags = u16::from_le_bytes(packet[14..16].try_into().unwrap());
    for (i, value) in stack.st.iter_mut().enumerate() {
        value.copy_from_slice(&packet[20 + i * 10..30 + i * 10]);
    }
    // The native 'before' snapshot is taken after FRSTOR/FNSAVE. Do the
    // same normalization before executing the modeled entry point.
    let control_ref = &mut control;
    x87!(@stack stack, control_ref; ;);
    write_state(&mut packet[100..188], control, stack);
    let mut errno = seed;
    inverse_trig(&mut stack, &mut errno, &mut control, op);
    write_state(&mut packet[188..276], control, stack);
    let mut scalar = 0_u32;
    let control_ref = &mut control;
    x87!(@stack stack, control_ref; "fst dword ptr [{v}]"; v = in(reg) &raw mut scalar);
    let _status_after_scalar = stack.status;
    for (slot, value) in packet[276..300]
        .chunks_exact_mut(4)
        .zip([seed, errno, 0, scalar, mxcsr, mxcsr])
    {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn oracle_command() -> std::process::Command {
    let exe = std::env::var_os("FPARKAN_CONTROL_ASIN_ORACLE").expect("oracle executable");
    let dll = std::env::var_os("FPARKAN_CONTROL_DLL").expect("Control.dll path");
    let mut command = std::process::Command::new(exe);
    command.arg(dll);
    command
}

#[test]
#[ignore = "requires the SHA-checked x86 control_asin oracle and GOG Control.dll"]
fn full_masked_control_matches_native() {
    let cases = native_cases();
    assert_eq!(cases.len(), 4608);
    let inputs: Vec<_> = cases
        .iter()
        .map(|&(op, cw, mxcsr, stack)| request(op, cw, mxcsr, stack))
        .collect();
    let results = crate::oracle::standalone_results(oracle_command(), 100, 200, &inputs);
    for (i, (input, (_, expected))) in inputs.iter().zip(results).enumerate() {
        let mut actual = input.clone();
        assert_eq!(rust_packet(&mut actual), 0);
        if let Some(offset) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            let (cw, before) = read_state(&expected[100..188]);
            let (after_cw, after) = read_state(&expected[188..276]);
            panic!("case {i}, input {input:02x?}, before {cw:04x} {before:?}, native {after_cw:04x} {after:?}, byte {offset}: native {:02x}, Rust {:02x}", expected[offset], actual[offset]);
        }
    }
}

fn generated_case(op: Operation) -> impl proptest::strategy::Strategy<Value = Vec<u8>> {
    use proptest::prelude::*;

    let value = prop_oneof![
        Just((0_u16, 0_u64)),
        (1_u64..=0x7fff_ffff_ffff_ffff).prop_map(|sig| (0, sig)),
        (0x3f00_u16..=0x4000, any::<u64>()).prop_map(|(exp, sig)| (exp, sig | (1 << 63))),
        (1_u16..=0x7ffe, any::<u64>()).prop_map(|(exp, sig)| (exp, sig | (1 << 63))),
        any::<u64>().prop_map(|sig| (0x7fff, sig | (1 << 63))),
        proptest::sample::select(vec![
            (0x3ffe, 0xffff_ffff_ffff_f800),
            (0x3ffe, u64::MAX),
            (0x3fff, 0x8000_0000_0000_0000),
            (0x3fff, 0x8000_0000_0000_0001),
            (0x3fff, 0x8000_0000_0000_0800),
            (0x7fff, 0x8000_0000_0000_0000),
            (0x7fff, 0xc000_0000_0000_0123),
            (0x7fff, 0x8000_0000_0000_0123),
        ]),
    ];
    (
        value,
        any::<bool>(),
        proptest::sample::select(vec![0_u16, 0x200, 0x300]),
        0_u16..4,
        1_usize..=3,
        0_usize..8,
        any::<u16>(),
        any::<u64>(),
        any::<[u8; 10]>(),
        any::<u16>(),
    )
        .prop_map(
            move |((exp, sig), negative, pc, rc, depth, top, flags, lower, residue, csr)| {
                let mut stack = X87Stack::EMPTY;
                stack.status = (flags & 0x473f) | ((top as u16) << 11);
                stack.st.fill(residue);
                for i in 0..depth {
                    let (exp, sig, tag) = if i == 0 {
                        let tag = if exp == 0 {
                            if sig == 0 {
                                1
                            } else {
                                2
                            }
                        } else if exp == 0x7fff {
                            2
                        } else {
                            0
                        };
                        (exp | ((negative as u16) << 15), sig, tag)
                    } else {
                        (if i == 1 { 0x3ffe } else { 0xbffe }, lower | (1 << 63), 0)
                    };
                    stack.st[i][..8].copy_from_slice(&sig.to_le_bytes());
                    stack.st[i][8..].copy_from_slice(&exp.to_le_bytes());
                    let shift = 2 * ((top + i) & 7);
                    stack.tags = (stack.tags & !(3 << shift)) | (tag << shift);
                }
                let mxcsr = 0x1f80 | (u32::from(csr) & 0xe03f);
                request(op, 0x7f | pc | (rc << 10), mxcsr, stack)
            },
        )
}

#[test]
#[ignore = "requires the SHA-checked x86 control_asin oracle and GOG Control.dll"]
fn generated_masked_control_matches_native() {
    for (op, rva) in [(Operation::Asin, 0x331f0_u32), (Operation::Acos, 0x33680)] {
        crate::property::compare(
            &format!("Control.dll RVA {rva:#x}"),
            crate::property::seed(u64::from(rva)),
            1024,
            generated_case(op),
            |packet| packet,
            |inputs| crate::oracle::standalone_results(oracle_command(), 100, 200, inputs),
            rust_packet,
        );
    }
}
