/// MisLoad.dll RVA 0x4a00
pub fn startup_110c0(
    object: &mut [u32; 2],
    image_base: u32,
    list: &mut [u32; 2],
    memory: &mut [u8],
    msize: impl FnMut(u32) -> u32,
    realloc: impl FnOnce(&mut [u8], u32, u32) -> u32,
) -> u32 {
    object[1] = 0;
    object[0] = image_base.wrapping_add(0xe28c);
    at_exit(
        image_base.wrapping_add(0x4a30),
        list,
        memory,
        msize,
        realloc,
    )
}

/// MisLoad.dll RVA 0x4a20
pub fn object_one(_object: &[u32; 2]) -> u32 {
    1
}

/// MisLoad.dll RVA 0x4a30
pub fn cleanup_110c0(object: &mut [u32; 2], image_base: u32) {
    object[0] = image_base.wrapping_add(0xe28c);
}

/// MisLoad.dll RVA 0x5d00
pub fn startup_11258(
    object: &mut [u32; 2],
    image_base: u32,
    list: &mut [u32; 2],
    memory: &mut [u8],
    msize: impl FnMut(u32) -> u32,
    realloc: impl FnOnce(&mut [u8], u32, u32) -> u32,
) -> u32 {
    init_11258(object, image_base);
    register_11258(image_base, list, memory, msize, realloc)
}

/// MisLoad.dll RVA 0x5d10
pub fn init_11258(object: &mut [u32; 2], image_base: u32) {
    object[1] = 0;
    object[0] = image_base.wrapping_add(0xe28c);
}

/// MisLoad.dll RVA 0x5d30
pub fn register_11258(
    image_base: u32,
    list: &mut [u32; 2],
    memory: &mut [u8],
    msize: impl FnMut(u32) -> u32,
    realloc: impl FnOnce(&mut [u8], u32, u32) -> u32,
) -> u32 {
    at_exit(
        image_base.wrapping_add(0x5d40),
        list,
        memory,
        msize,
        realloc,
    )
}

/// MisLoad.dll RVA 0x5d40
pub fn cleanup_11258(object: &mut [u32; 2], image_base: u32) {
    object[0] = image_base.wrapping_add(0xe28c);
}

/// MisLoad.dll RVA 0x6630
pub fn startup_114c8(
    object: &mut [u32; 2],
    image_base: u32,
    list: &mut [u32; 2],
    memory: &mut [u8],
    msize: impl FnMut(u32) -> u32,
    realloc: impl FnOnce(&mut [u8], u32, u32) -> u32,
) -> u32 {
    init_114c8(object, image_base);
    register_114c8(image_base, list, memory, msize, realloc)
}

/// MisLoad.dll RVA 0x6640
pub fn init_114c8(object: &mut [u32; 2], image_base: u32) {
    object[1] = 0;
    object[0] = image_base.wrapping_add(0xe28c);
}

/// MisLoad.dll RVA 0x6660
pub fn register_114c8(
    image_base: u32,
    list: &mut [u32; 2],
    memory: &mut [u8],
    msize: impl FnMut(u32) -> u32,
    realloc: impl FnOnce(&mut [u8], u32, u32) -> u32,
) -> u32 {
    at_exit(
        image_base.wrapping_add(0x6670),
        list,
        memory,
        msize,
        realloc,
    )
}

/// MisLoad.dll RVA 0x6670
pub fn cleanup_114c8(object: &mut [u32; 2], image_base: u32) {
    object[0] = image_base.wrapping_add(0xe28c);
}

/// MisLoad.dll RVA 0x78d7
///
/// `list` хранит конец (0x12bb0) и начало (0x12bb4) как смещения в `memory`.
pub fn on_exit(
    callback: u32,
    list: &mut [u32; 2],
    memory: &mut [u8],
    mut msize: impl FnMut(u32) -> u32,
    realloc: impl FnOnce(&mut [u8], u32, u32) -> u32,
) -> u32 {
    let begin = list[1];
    let size = msize(begin);
    if size < list[0].wrapping_sub(begin).wrapping_add(4) {
        let new_size = msize(begin).wrapping_add(16);
        let new_begin = realloc(memory, begin, new_size);
        if new_begin == 0 {
            return 0;
        }

        let difference = list[0].wrapping_sub(begin) as i32;
        list[1] = new_begin;
        let count = difference >> 2;
        list[0] = new_begin.wrapping_add(count.wrapping_mul(4) as u32);
    }

    let end = list[0];
    memory[end as usize..][..4].copy_from_slice(&callback.to_le_bytes());
    list[0] = end.wrapping_add(4);
    callback
}

/// MisLoad.dll RVA 0x7944
pub fn at_exit(
    callback: u32,
    list: &mut [u32; 2],
    memory: &mut [u8],
    msize: impl FnMut(u32) -> u32,
    realloc: impl FnOnce(&mut [u8], u32, u32) -> u32,
) -> u32 {
    let result = on_exit(callback, list, memory, msize, realloc);
    let (_, carry) = 0u32.overflowing_sub(result);
    let mask = 0u32.wrapping_sub(u32::from(carry));
    mask.wrapping_neg().wrapping_sub(1)
}
