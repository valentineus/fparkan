use crate::settings::Settings;

// Terrain.dll RVA 0x383e0
#[allow(clippy::too_many_arguments)]
pub fn initialize_settings(
    block: &mut Settings,
    image_base: u32,
    get: impl FnOnce() -> u32,
    mut capability: impl FnMut(u32, u32) -> u32,
    release: impl FnOnce(u32) -> u32,
    message: impl FnOnce(u32),
    create: impl FnOnce() -> u32,
    register: impl FnOnce(u32, u32, &mut Settings) -> u32,
) -> u32 {
    let renderer = get_renderer(get);
    if renderer != 0 {
        if capability(renderer, 6) == 0 {
            block.values[25] = 0;
            block.enabled[25] = 0;
        }
        if capability(renderer, 10) == 0 {
            block.values[30] = 0;
            block.enabled[30] = 0;
        }
        release(renderer);
    } else {
        message_box(image_base.wrapping_add(0x6ccb4), message);
    }
    let manager = create_game_settings(create);
    register(manager, 0x1e, block)
}

// Terrain.dll RVA 0x386b0
pub fn load_name(
    instance: u32,
    index: u32,
    image_base: u32,
    buffer: &mut [u8; 50],
    load: impl FnOnce(u32, u32, &mut [u8; 50], i32) -> i32,
) -> u32 {
    load(instance, index & 0xffff, buffer, 50);
    image_base.wrapping_add(0x726c8)
}

// Terrain.dll RVA 0x54848
pub fn get_renderer(get: impl FnOnce() -> u32) -> u32 {
    get()
}

// Terrain.dll RVA 0x54872
pub fn message_box(msg_va: u32, message: impl FnOnce(u32)) {
    message(msg_va);
}

// Terrain.dll RVA 0x54890
pub fn create_game_settings(create: impl FnOnce() -> u32) -> u32 {
    create()
}
