//! Effect.dll settings. Each LoadStringA destination holds 128 bytes.

/// Effect.dll RVA 0x14816. Import thunk for World3D.dll!CreateGameSettings.
pub fn create_game_settings(create: impl FnOnce() -> u32) -> u32 {
    create()
}

/// Effect.dll RVA 0x14090. The block at RVA 0x255d8 is populated after
/// obtaining the settings interface and before calling its slot +0x24.
pub fn initialize_settings(
    block: &mut [u8],
    module: u32,
    create: impl FnOnce() -> u32,
    mut load: impl FnMut(u32, u32, &mut [u8; 128]) -> u32,
    register: impl FnOnce(u32, u32, &mut [u8]) -> u32,
) -> u32 {
    let settings = create_game_settings(create);
    load_settings_strings(block, module, &mut load);
    register(settings, 0x14, block)
}

/// Effect.dll RVA 0xe9c0. LoadStringA takes the module handle at RVA 0x26c4c.
/// The original issues every call, leaving the final return value in EAX.
pub fn load_settings_strings(
    block: &mut [u8],
    module: u32,
    load: &mut impl FnMut(u32, u32, &mut [u8; 128]) -> u32,
) -> u32 {
    let mut read = |id, offset: usize| {
        load(
            module,
            id,
            (&mut block[offset..offset + 128]).try_into().unwrap(),
        )
    };
    read(0, 0x084);
    read(1, 0x104);
    read(2, 0x184);
    read(3, 0x204);
    read(4, 0x284);
    read(5, 0x304);
    read(0x106, 0x384);
    read(0x107, 0x404);
    read(0x108, 0x484);
    read(0x109, 0x504);
    read(0x10a, 0x584);
    read(0x20b, 0x604);
    read(0x20c, 0x684);
    read(0x20d, 0x704);
    read(0x20e, 0x784);
    read(0x10f, 0x804);
    read(0x310, 0x884);
    read(0x311, 0x904);
    read(0x312, 0x984);
    read(0x313, 0xa04);
    read(0x0f0, 0x1094);
    read(0x1f0, 0x1114);
    load_lod_distribution_name(block, module, 0x2f0, load);
    load_lod_distribution_name(block, module, 0x3f0, load);
    load_high_quality_lod_name(block, module, 0x0f1, load);
    load_high_quality_lod_name(block, module, 0x1f1, load);
    load_high_quality_lod_name(block, module, 0x2f1, load);
    load_high_quality_lod_name(block, module, 0x3f1, load)
}

/// Effect.dll RVA 0xecc0. Only the destination index drops the low byte.
pub fn load_lod_distribution_name(
    block: &mut [u8],
    module: u32,
    id: u32,
    load: &mut impl FnMut(u32, u32, &mut [u8; 128]) -> u32,
) -> u32 {
    let offset = 0x1094 + ((id >> 8) << 7) as usize;
    load(
        module,
        id,
        (&mut block[offset..offset + 128]).try_into().unwrap(),
    )
}

/// Effect.dll RVA 0xecf0. Only the destination index drops the low byte.
pub fn load_high_quality_lod_name(
    block: &mut [u8],
    module: u32,
    id: u32,
    load: &mut impl FnMut(u32, u32, &mut [u8; 128]) -> u32,
) -> u32 {
    let offset = 0x12a4 + ((id >> 8) << 7) as usize;
    load(
        module,
        id,
        (&mut block[offset..offset + 128]).try_into().unwrap(),
    )
}
