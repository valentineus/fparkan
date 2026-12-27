use super::*;

#[test]
fn mask_uses_every_live_flag_and_part_snapshots_it() {
    let mut mask = 0xa5a5_a5a5;
    initialize_position_mask_29140(&POSITION_FLAGS, &mut mask);
    assert_eq!(mask, 0xfff);
    for i in 0..12 {
        let mut flags = [0; 12];
        flags[i] = 1u32.rotate_left(i as u32 * 3);
        initialize_position_mask_29140(&flags, &mut mask);
        assert_eq!(mask, flags[i], "flag {i}");
        let mut part = [u32::MAX; 4];
        prepare_part_position_291b0(mask, &mut part);
        mask = !mask;
        assert_eq!(part, [flags[i], 0, 0, 1]);
    }
    initialize_position_mask_29140(&[0; 12], &mut mask);
    assert_eq!(mask, 0);
}

#[test]
fn whole_snapshots_the_current_mask_independently_of_part() {
    let mut whole = [u32::MAX; 4];
    let mut part = [u32::MAX; 4];
    for mask in [0, 1, 0xfff, 0x8000_0000, u32::MAX] {
        prepare_part_position_291b0(!mask, &mut part);
        assert_eq!(prepare_whole_position_291e0(mask, &mut whole), mask);
        assert_eq!(whole, [mask, 0, 1, 2]);
        assert_eq!(part, [!mask, 0, 0, 1]);
    }
}

#[test]
#[ignore = "requires the original 32-bit GOG Control.dll"]
fn whole_matches_native_memory_and_eax() {
    // Includes the Whole descriptor, the source mask and the Part descriptor.
    const SIZE: usize = 0x120;
    const MASK: usize = 0x28;
    let inputs: Vec<Vec<u8>> = (0..64_u32)
        .map(|seed| {
            let mut value = seed;
            let mut bytes: Vec<u8> = (0..SIZE)
                .map(|_| {
                    value = value.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (value >> 24) as u8
                })
                .collect();
            let mask = match seed {
                0 => 0,
                1 => 0xfff,
                2 => u32::MAX,
                3 => 0x8000_0000,
                _ => value,
            };
            bytes[MASK..MASK + 4].copy_from_slice(&mask.to_le_bytes());
            bytes
        })
        .collect();
    crate::oracle::compare("Control.dll", 0x291e0, 0x48000, &inputs, |bytes| {
        let mask = u32::from_le_bytes(bytes[MASK..MASK + 4].try_into().unwrap());
        let mut whole = [0; 4];
        let eax = prepare_whole_position_291e0(mask, &mut whole);
        for (destination, word) in bytes[..16].chunks_exact_mut(4).zip(whole) {
            destination.copy_from_slice(&word.to_le_bytes());
        }
        eax
    });
}

fn read_mask(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().unwrap())
}

#[test]
#[ignore = "requires the original 32-bit GOG Control.dll"]
fn position_mask_and_part_match_native() {
    // The contiguous image from +0x48028 through +0x4811f includes the
    // unrelated Whole descriptor and all bytes between it and Part.
    const SIZE: usize = 0xf8;
    const PART: usize = 0xe8;
    let inputs: Vec<Vec<u8>> = (0..64_u32)
        .map(|seed| {
            let mut value = seed;
            (0..SIZE)
                .map(|_| {
                    value = value.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (value >> 24) as u8
                })
                .collect()
        })
        .collect();
    crate::oracle::compare("Control.dll", 0x29140, 0x48028, &inputs, |bytes| {
        let mut mask = read_mask(bytes);
        initialize_position_mask_29140(&POSITION_FLAGS, &mut mask);
        bytes[..4].copy_from_slice(&mask.to_le_bytes());
        mask
    });
    crate::oracle::compare("Control.dll", 0x291b0, 0x48028, &inputs, |bytes| {
        let mut part = [0; 4];
        prepare_part_position_291b0(read_mask(bytes), &mut part);
        for (dst, word) in bytes[PART..PART + 16].chunks_exact_mut(4).zip(part) {
            dst.copy_from_slice(&word.to_le_bytes());
        }
        0
    });
}
