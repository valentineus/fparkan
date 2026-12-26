use super::*;
use proptest::prelude::*;
use std::path::Path;
use std::process::Command;

const REQUEST: usize = 16;
const RESPONSE: usize = 200;

fn read_word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn write_word(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn packet(bits: u64, mode: u32, errno: u32) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    bytes[..8].copy_from_slice(&bits.to_le_bytes());
    write_word(&mut bytes, 8, mode);
    write_word(&mut bytes, 12, errno);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let bits = u64::from_le_bytes(bytes[..8].try_into().unwrap());
    let mode = read_word(bytes, 8) as usize;
    let mut errno = read_word(bytes, 12);
    let mut stack = initial_stack(mode);
    ceil_3338a(&mut stack, &mut errno, bits);
    let reply = &mut bytes[REQUEST..];
    for (offset, value) in [
        (0, errno),
        (4, 0x007f),
        (8, u32::from(stack.status)),
        (12, u32::from(stack.tags)),
        (16, 0x1f80),
    ] {
        write_word(reply, offset, value);
    }
    for (destination, register) in reply[20..100].chunks_exact_mut(10).zip(stack.st) {
        destination.copy_from_slice(&register);
    }
    let integer = stack.fistp_m64() as u64;
    for (offset, value) in [
        (100, integer as u32),
        (104, (integer >> 32) as u32),
        (108, 0x007f),
        (112, u32::from(stack.status)),
        (116, u32::from(stack.tags)),
    ] {
        write_word(reply, offset, value);
    }
    for (destination, register) in reply[120..200].chunks_exact_mut(10).zip(stack.st) {
        destination.copy_from_slice(&register);
    }
    0
}

fn original(module: &str, inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe =
        std::env::var_os("FPARKAN_CONTROL_CEIL_ORACLE").expect("set FPARKAN_CONTROL_CEIL_ORACLE");
    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("set FPARKAN_GOG_ROOT");
    let mut command = Command::new(exe);
    command.arg(Path::new(&root).join(module));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn ceil_matches_original_vectors() {
    assert_eq!(replay_round(CEIL_VECTORS, "C", ceil_3338a), (19, None));
}

#[test]
#[ignore = "requires SHA-checked x86 control_ceil oracle and GOG DLLs"]
fn generated_ceil_matches_original_copies() {
    let bits =
        prop_oneof![
            any::<u64>(),
            proptest::sample::select(vec![
                0,
                0x8000_0000_0000_0000,
                1,
                0x8000_0000_0000_0001,
                0x0010_0000_0000_0000,
                0x3fef_ffff_ffff_ffff,
                0x3ff0_0000_0000_0000,
                0x3ff0_0000_0000_0001,
                0xbff0_0000_0000_0001,
                0x43df_ffff_ffff_ffff,
                0x43e0_0000_0000_0000,
                0xc3e0_0000_0000_0000,
                0x7ff0_0000_0000_0000,
                0xfff0_0000_0000_0000,
                0x7ff8_0000_0000_0000,
                0x7ff0_0000_0000_0001,
                0xfff8_1234_5678_9abc,
                0x7ff7_ffff_ffff_ffff,
            ]),
            (any::<bool>(), 1_u64..=0x000f_ffff_ffff_ffff).prop_map(
                |(negative, payload)| ((negative as u64) << 63) | 0x7ff0_0000_0000_0000 | payload
            ),
            (any::<bool>(), 1_u64..=0x000f_ffff_ffff_ffff)
                .prop_map(|(negative, payload)| ((negative as u64) << 63) | payload),
        ];
    for (module, rva) in [("Control.dll", 0x3338a_u32), ("Terrain.dll", 0x58b24_u32)] {
        crate::property::compare(
            &format!("{module} RVA {rva:#x}"),
            crate::property::seed(u64::from(rva)),
            1024,
            (bits.clone(), 0_u32..7, any::<u32>()),
            |(bits, mode, errno)| packet(bits, mode, errno),
            |inputs| original(module, inputs),
            run,
        );
    }
}

// Control.dll 0x3338a and Terrain.dll 0x58b24 produced identical snapshots.
const CEIL_VECTORS: &str = r#"C 0 0000000000000000 55ac00ff 007f 7800 7fff 00000000000000000000 0000000000000000 007f 4000 ffff 00000000000000000000
C 0 8000000000000000 55ac00ff 007f 7800 7fff 00000000000000000080 0000000000000000 007f 4000 ffff 00000000000000000080
C 0 0000000000000001 55ac00ff 007f 3822 3fff 0000000000000080ff3f 0000000000000001 007f 0022 ffff 0000000000000080ff3f
C 0 8000000000000001 55ac00ff 007f 3822 7fff 00000000000000000080 0000000000000000 007f 0022 ffff 00000000000000000080
C 0 3fe0000000000000 55ac00ff 007f 3820 3fff 0000000000000080ff3f 0000000000000001 007f 0020 ffff 0000000000000080ff3f
C 0 bfe0000000000000 55ac00ff 007f 3820 7fff 00000000000000000080 0000000000000000 007f 0020 ffff 00000000000000000080
C 0 3ff0000000000001 55ac00ff 007f 3820 3fff 00000000000000800040 0000000000000002 007f 0020 ffff 00000000000000800040
C 3 4008000000000000 55ac00ff 007f 6822 03ff 00000000000000c00040 0000000000000003 007f 7022 0fff 00000000000000c00040
C 0 41f0000000100000 55ac00ff 007f 7800 3fff 00000080000000801f40 0000000100000001 007f 4000 ffff 00000080000000801f40
C 0 43e0000000000000 55ac00ff 007f 7800 3fff 00000000000000803e40 8000000000000000 007f 4001 ffff 00000000000000803e40
C 0 7ff0000000000000 55ac00ff 007f 3800 bfff 0000000000000080ff7f 8000000000000000 007f 0001 ffff 0000000000000080ff7f
C 5 7ff0000000000000 00000021 007f 3841 8000 0000000000000080ff7f 8000000000000000 007f 0041 c000 0000000000000080ff7f
C 0 fff0000000000000 55ac00ff 007f 3800 bfff 0000000000000080ffff 8000000000000000 007f 0001 ffff 0000000000000080ffff
C 0 7ff8000000000000 00000021 007f 3800 bfff 00000000000000c0ff7f 8000000000000000 007f 0001 ffff 00000000000000c0ff7f
C 0 fff8123456789abc 00000021 007f 3800 bfff 00e0d5c4b3a291c0ffff 8000000000000000 007f 0001 ffff 00e0d5c4b3a291c0ffff
C 0 7ff0000000000001 00000021 007f 3801 bfff 00080000000000c0ff7f 8000000000000000 007f 0001 ffff 00080000000000c0ff7f
C 3 7ff7ffffffffffff 00000021 007f 2823 0bff 00f8ffffffffffffff7f 8000000000000000 007f 3023 0fff 00f8ffffffffffffff7f
C 5 7ff7ffffffffffff 00000021 007f 3841 8000 00f8ffffffffffffff7f 8000000000000000 007f 0041 c000 00f8ffffffffffffff7f
C 6 7ff7ffffffffffff 00000021 007f 7d01 bfff 00f8ffffffffffffff7f 8000000000000000 007f 4501 ffff 00f8ffffffffffffff7f
"#;
