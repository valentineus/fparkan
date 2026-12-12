// Several exports share their entry points with other names. A bare RET
// leaves EAX intact. The array length is the number of stack words popped.
/// Ngi32.dll RVA 0x2590.
pub fn ngi_tune_direct_draw(_eax: u32, _args: [u32; 2]) -> u32 {
    0
}

/// Ngi32.dll RVA 0x25a0.
pub fn vrt_set_view_pos(eax: u32, _args: [u32; 2]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x25b0.
pub fn vrt_set_origin(eax: u32, _args: [u32; 3]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x25c0.
pub fn vrt_redraw_rect(eax: u32, _args: [u32; 5]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x25d0.
pub fn vrt_put_pixel(eax: u32, _args: [u32; 4]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x25e0.
pub fn vrt_bind(_eax: u32, _args: [u32; 6]) -> u32 {
    0
}

/// Ngi32.dll RVA 0x25f0.
pub fn vrt_browse(_eax: u32, _args: [u32; 4]) -> u32 {
    0
}

/// Ngi32.dll RVA 0x2600.
pub fn vrt_set_fade_table(eax: u32, _args: [u32; 6]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x2610.
pub fn ngi_str_length(_eax: u32, _args: [u32; 3]) -> u32 {
    0
}

/// Ngi32.dll RVA 0x2620.
pub fn n3d_get_portal_clip_rect(_eax: u32, _args: [u32; 8]) -> u32 {
    0
}

/// Ngi32.dll RVA 0x2630.
pub fn vrt_set_clip_rect(_eax: u32, _args: [u32; 5]) -> u32 {
    0
}

/// Ngi32.dll RVA 0x2640.
pub fn vrt_line(eax: u32, _args: [u32; 7]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x2650.
pub fn vrt_rotate_image_old(eax: u32, _args: [u32; 8]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x2660.
pub fn vrt_get_cmp(_eax: u32, _args: [u32; 1]) -> u32 {
    0
}

/// Ngi32.dll RVA 0x23d0.
pub fn return_23d0(eax: u32, _args: [u32; 0]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x2990.
pub fn ngi_profile_start(eax: u32, _args: [u32; 0]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x2a00.
pub fn ngi_fixed_mem_max_block(_eax: u32, _args: [u32; 0]) -> u32 {
    0
}

/// Ngi32.dll RVA 0x47d0.
pub fn return_47d0(eax: u32, _args: [u32; 0]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x8300.
pub fn return_8300(eax: u32, _args: [u32; 0]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0xd290.
pub fn vrt_unbind(eax: u32, _args: [u32; 1]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0xf210.
pub fn return_f210(eax: u32, _args: [u32; 0]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x12910.
pub fn return_12910(eax: u32, _args: [u32; 0]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x15850.
pub fn return_15850(eax: u32, _args: [u32; 0]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x169e0.
pub fn return_169e0(eax: u32, _args: [u32; 0]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x19260.
pub fn return_19260(eax: u32, _args: [u32; 0]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x20120.
pub fn return_20120(eax: u32, _args: [u32; 0]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x208d0.
pub fn return_208d0(eax: u32, _args: [u32; 1]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x2a52b.
pub fn return_2a52b(eax: u32, _args: [u32; 0]) -> u32 {
    eax
}

/// Ngi32.dll RVA 0x2f221.
pub fn return_2f221(_eax: u32, _args: [u32; 0]) -> u32 {
    1
}

/// Ngi32.dll RVA 0x2f381.
pub fn return_2f381(_eax: u32, _args: [u32; 0]) -> u32 {
    1
}

/// Ngi32.dll RVA 0x2f435.
pub fn return_2f435(_eax: u32, _args: [u32; 0]) -> u32 {
    1
}

/// Ngi32.dll RVA 0x30381.
pub fn return_30381(_eax: u32, _args: [u32; 0]) -> u32 {
    0
}

/// Ngi32.dll RVA 0x2f90 initializes the dispatch table.
///
/// `words` covers the globals at RVAs `0x3a058..0x3a36c`.
pub fn init_dispatch(words: &mut [u32; 197], image_base: u32) -> u32 {
    words[(0x1f8 - 0x058) / 4] = image_base.wrapping_add(0x25750);
    words[(0x1fc - 0x058) / 4] = image_base.wrapping_add(0x25750);
    words[(0x250 - 0x058) / 4] = image_base.wrapping_add(0x23160);
    words[(0x254 - 0x058) / 4] = image_base.wrapping_add(0x23160);
    words[(0x270 - 0x058) / 4] = image_base.wrapping_add(0x23250);
    words[(0x274 - 0x058) / 4] = image_base.wrapping_add(0x23250);
    words[(0x290 - 0x058) / 4] = image_base.wrapping_add(0x23340);
    words[(0x294 - 0x058) / 4] = image_base.wrapping_add(0x23340);
    words[(0x358 - 0x058) / 4] = image_base.wrapping_add(0x20870);
    words[(0x35c - 0x058) / 4] = image_base.wrapping_add(0x208a0);
    words[(0x200 - 0x058) / 4] = image_base.wrapping_add(0x206b0);
    words[(0x19c - 0x058) / 4] = image_base.wrapping_add(0x20120);
    words[(0x1c0 - 0x058) / 4] = image_base.wrapping_add(0x203f0);
    words[(0x218 - 0x058) / 4] = image_base.wrapping_add(0x208d0);
    words[(0x21c - 0x058) / 4] = image_base.wrapping_add(0x208d0);
    words[(0x1b4 - 0x058) / 4] = image_base.wrapping_add(0x26020);
    words[(0x1b8 - 0x058) / 4] = image_base.wrapping_add(0x26070);
    words[(0x1bc - 0x058) / 4] = image_base.wrapping_add(0x262f0);
    words[(0x368 - 0x058) / 4] = image_base.wrapping_add(0x24510);
    words[(0x364 - 0x058) / 4] = image_base.wrapping_add(0x244d0);
    words[(0x1a0 - 0x058) / 4] = image_base.wrapping_add(0x20250);
    words[(0x1a4 - 0x058) / 4] = image_base.wrapping_add(0x202e0);
    words[(0x1a8 - 0x058) / 4] = image_base.wrapping_add(0x20130);
    words[(0x1ac - 0x058) / 4] = image_base.wrapping_add(0x201b0);
    words[(0x1c4 - 0x058) / 4] = image_base.wrapping_add(0x20420);
    words[(0x360 - 0x058) / 4] = image_base.wrapping_add(0x207a0);
    words[(0x1e4 - 0x058) / 4] = image_base.wrapping_add(0x20760);
    words[(0x1e8 - 0x058) / 4] = image_base.wrapping_add(0x20720);
    words[(0x1c8 - 0x058) / 4] = image_base.wrapping_add(0x20520);
    words[(0x1cc - 0x058) / 4] = image_base.wrapping_add(0x205a0);
    words[(0x1d0 - 0x058) / 4] = image_base.wrapping_add(0x20630);
    words[(0x1d4 - 0x058) / 4] = image_base.wrapping_add(0x20660);
    words[(0x1d8 - 0x058) / 4] = image_base.wrapping_add(0x20360);
    words[(0x1dc - 0x058) / 4] = image_base.wrapping_add(0x203c0);
    words[(0x210 - 0x058) / 4] = image_base.wrapping_add(0x23e40);
    words[(0x214 - 0x058) / 4] = image_base.wrapping_add(0x23eb0);
    words[(0x1b0 - 0x058) / 4] = image_base.wrapping_add(0x20210);
    words[(0x204 - 0x058) / 4] = image_base.wrapping_add(0x253f0);
    words[(0x208 - 0x058) / 4] = image_base.wrapping_add(0x25470);
    words[(0x20c - 0x058) / 4] = image_base.wrapping_add(0x25500);
    words[(0x1ec - 0x058) / 4] = image_base.wrapping_add(0x25590);
    words[(0x1f0 - 0x058) / 4] = image_base.wrapping_add(0x25690);
    words[(0x1f4 - 0x058) / 4] = image_base.wrapping_add(0x256e0);
    words[(0x1e0 - 0x058) / 4] = image_base.wrapping_add(0x255f0);
    words[(0x238 - 0x058) / 4] = image_base.wrapping_add(0x208e0);
    words[(0x23c - 0x058) / 4] = image_base.wrapping_add(0x20e60);
    words[(0x240 - 0x058) / 4] = image_base.wrapping_add(0x213e0);
    words[(0x244 - 0x058) / 4] = image_base.wrapping_add(0x21ae0);
    words[(0x248 - 0x058) / 4] = image_base.wrapping_add(0x22360);
    words[(0x24c - 0x058) / 4] = image_base.wrapping_add(0x229e0);
    words[(0x258 - 0x058) / 4] = image_base.wrapping_add(0x20990);
    words[(0x25c - 0x058) / 4] = image_base.wrapping_add(0x20f10);
    words[(0x260 - 0x058) / 4] = image_base.wrapping_add(0x214c0);
    words[(0x264 - 0x058) / 4] = image_base.wrapping_add(0x21bf0);
    words[(0x268 - 0x058) / 4] = image_base.wrapping_add(0x22430);
    words[(0x26c - 0x058) / 4] = image_base.wrapping_add(0x22ad0);
    words[(0x278 - 0x058) / 4] = image_base.wrapping_add(0x20a40);
    words[(0x27c - 0x058) / 4] = image_base.wrapping_add(0x20fc0);
    words[(0x280 - 0x058) / 4] = image_base.wrapping_add(0x215a0);
    words[(0x284 - 0x058) / 4] = image_base.wrapping_add(0x21d00);
    words[(0x288 - 0x058) / 4] = image_base.wrapping_add(0x22500);
    words[(0x28c - 0x058) / 4] = image_base.wrapping_add(0x22bc0);
    words[(0x298 - 0x058) / 4] = image_base.wrapping_add(0x20af0);
    words[(0x29c - 0x058) / 4] = image_base.wrapping_add(0x21070);
    words[(0x2a0 - 0x058) / 4] = image_base.wrapping_add(0x21680);
    words[(0x2a4 - 0x058) / 4] = image_base.wrapping_add(0x21e10);
    words[(0x2a8 - 0x058) / 4] = image_base.wrapping_add(0x225d0);
    words[(0x2ac - 0x058) / 4] = image_base.wrapping_add(0x22cb0);
    words[(0x2b0 - 0x058) / 4] = image_base.wrapping_add(0x23430);
    words[(0x2b4 - 0x058) / 4] = image_base.wrapping_add(0x23430);
    words[(0x2b8 - 0x058) / 4] = image_base.wrapping_add(0x20ba0);
    words[(0x2bc - 0x058) / 4] = image_base.wrapping_add(0x21120);
    words[(0x2d0 - 0x058) / 4] = image_base.wrapping_add(0x23520);
    words[(0x2d4 - 0x058) / 4] = image_base.wrapping_add(0x23520);
    words[(0x2f0 - 0x058) / 4] = image_base.wrapping_add(0x23610);
    words[(0x2f4 - 0x058) / 4] = image_base.wrapping_add(0x23610);
    words[(0x310 - 0x058) / 4] = image_base.wrapping_add(0x23700);
    words[(0x314 - 0x058) / 4] = image_base.wrapping_add(0x23700);
    words[(0x330 - 0x058) / 4] = image_base.wrapping_add(0x237f0);
    words[(0x334 - 0x058) / 4] = image_base.wrapping_add(0x237f0);
    words[(0x350 - 0x058) / 4] = image_base.wrapping_add(0x23d60);
    words[(0x354 - 0x058) / 4] = image_base.wrapping_add(0x23d60);
    words[(0x0d0 - 0x058) / 4] = image_base.wrapping_add(0x23f40);
    words[0] = image_base.wrapping_add(0x23f40);
    words[(0x0d4 - 0x058) / 4] = image_base.wrapping_add(0x24020);
    words[(0x05c - 0x058) / 4] = image_base.wrapping_add(0x24020);
    words[(0x0d8 - 0x058) / 4] = image_base.wrapping_add(0x24100);
    words[(0x060 - 0x058) / 4] = image_base.wrapping_add(0x24100);
    words[(0x0e0 - 0x058) / 4] = image_base.wrapping_add(0x241e0);
    words[(0x064 - 0x058) / 4] = image_base.wrapping_add(0x241e0);
    words[(0x0c8 - 0x058) / 4] = image_base.wrapping_add(0x242c0);
    words[(0x068 - 0x058) / 4] = image_base.wrapping_add(0x242c0);
    words[(0x0dc - 0x058) / 4] = image_base.wrapping_add(0x24180);
    words[(0x078 - 0x058) / 4] = image_base.wrapping_add(0x24180);
    words[(0x2c0 - 0x058) / 4] = image_base.wrapping_add(0x21760);
    words[(0x2c4 - 0x058) / 4] = image_base.wrapping_add(0x21f20);
    words[(0x2c8 - 0x058) / 4] = image_base.wrapping_add(0x226a0);
    words[(0x2cc - 0x058) / 4] = image_base.wrapping_add(0x22da0);
    words[(0x2d8 - 0x058) / 4] = image_base.wrapping_add(0x20c50);
    words[(0x2dc - 0x058) / 4] = image_base.wrapping_add(0x211d0);
    words[(0x2e0 - 0x058) / 4] = image_base.wrapping_add(0x21840);
    words[(0x2e4 - 0x058) / 4] = image_base.wrapping_add(0x22030);
    words[(0x2e8 - 0x058) / 4] = image_base.wrapping_add(0x22770);
    words[(0x2ec - 0x058) / 4] = image_base.wrapping_add(0x22e90);
    words[(0x2f8 - 0x058) / 4] = image_base.wrapping_add(0x20d00);
    words[(0x2fc - 0x058) / 4] = image_base.wrapping_add(0x21280);
    words[(0x300 - 0x058) / 4] = image_base.wrapping_add(0x21920);
    words[(0x304 - 0x058) / 4] = image_base.wrapping_add(0x22140);
    words[(0x308 - 0x058) / 4] = image_base.wrapping_add(0x22840);
    words[(0x30c - 0x058) / 4] = image_base.wrapping_add(0x22f80);
    words[(0x318 - 0x058) / 4] = image_base.wrapping_add(0x20db0);
    words[(0x31c - 0x058) / 4] = image_base.wrapping_add(0x21330);
    words[(0x320 - 0x058) / 4] = image_base.wrapping_add(0x21a00);
    words[(0x324 - 0x058) / 4] = image_base.wrapping_add(0x22250);
    words[(0x328 - 0x058) / 4] = image_base.wrapping_add(0x22910);
    words[(0x32c - 0x058) / 4] = image_base.wrapping_add(0x23070);
    words[(0x338 - 0x058) / 4] = image_base.wrapping_add(0x238e0);
    words[(0x33c - 0x058) / 4] = image_base.wrapping_add(0x23980);
    words[(0x340 - 0x058) / 4] = image_base.wrapping_add(0x23a20);
    words[(0x344 - 0x058) / 4] = image_base.wrapping_add(0x23af0);
    words[(0x348 - 0x058) / 4] = image_base.wrapping_add(0x23be0);
    words[(0x34c - 0x058) / 4] = image_base.wrapping_add(0x23c90);
    words[(0x104 - 0x058) / 4] = image_base.wrapping_add(0x18e30);
    words[(0x0f8 - 0x058) / 4] = image_base.wrapping_add(0x18eb0);
    words[(0x100 - 0x058) / 4] = image_base.wrapping_add(0x18f30);
    words[(0x06c - 0x058) / 4] = image_base.wrapping_add(0x24360);
    words[(0x10c - 0x058) / 4] = image_base.wrapping_add(0x24410);
    words[(0x070 - 0x058) / 4] = image_base.wrapping_add(0x23fc0);
    words[(0x108 - 0x058) / 4] = image_base.wrapping_add(0x15300);
    words[(0x0fc - 0x058) / 4] = image_base.wrapping_add(0x15540);
    words[(0x074 - 0x058) / 4] = image_base.wrapping_add(0x240a0);
    words[(0x0f4 - 0x058) / 4] = image_base.wrapping_add(0x154e0);
    words[(0x0e4 - 0x058) / 4] = image_base.wrapping_add(0x24260);
    words[(0x07c - 0x058) / 4] = image_base.wrapping_add(0x24260);
    words[(0x080 - 0x058) / 4] = image_base.wrapping_add(0x245f0);
    words[(0x084 - 0x058) / 4] = image_base.wrapping_add(0x24660);
    words[(0x088 - 0x058) / 4] = image_base.wrapping_add(0x24740);
    words[(0x08c - 0x058) / 4] = image_base.wrapping_add(0x246b0);
    words[(0x0f0 - 0x058) / 4] = image_base.wrapping_add(0x24a50);
    words[(0x098 - 0x058) / 4] = image_base.wrapping_add(0x17c50);
    words[(0x090 - 0x058) / 4] = image_base.wrapping_add(0x17e60);
    let flag_15c = words[(0x15c - 0x058) / 4] != 0;
    words[(0x0b0 - 0x058) / 4] = image_base.wrapping_add(0x17f50);
    words[(0x09c - 0x058) / 4] = image_base.wrapping_add(0x17f50);
    words[(0x0cc - 0x058) / 4] = image_base.wrapping_add(0x18a40);
    words[(0x0b4 - 0x058) / 4] = image_base.wrapping_add(0x18a40);
    words[(0x0c4 - 0x058) / 4] = image_base.wrapping_add(0x248f0);
    words[(0x0c0 - 0x058) / 4] = image_base.wrapping_add(0x248f0);
    words[(0x0ec - 0x058) / 4] = image_base.wrapping_add(0x24980);
    words[(0x0e8 - 0x058) / 4] = image_base.wrapping_add(0x24980);
    words[(0x094 - 0x058) / 4] = image_base.wrapping_add(0x17d70);
    words[(0x0a0 - 0x058) / 4] = image_base.wrapping_add(0x18460);
    words[(0x0a4 - 0x058) / 4] = image_base.wrapping_add(0x18070);
    words[(0x11c - 0x058) / 4] = image_base.wrapping_add(0x18740);
    words[(0x120 - 0x058) / 4] = image_base.wrapping_add(0x18260);
    words[(0x0a8 - 0x058) / 4] = image_base.wrapping_add(0x248a0);
    words[(0x0ac - 0x058) / 4] = image_base.wrapping_add(0x247e0);
    words[(0x0b8 - 0x058) / 4] = image_base.wrapping_add(0x18c50);
    words[(0x0bc - 0x058) / 4] = image_base.wrapping_add(0x18d00);
    words[(0x114 - 0x058) / 4] = image_base.wrapping_add(0x24ae0);
    words[(0x110 - 0x058) / 4] = image_base.wrapping_add(0x24ae0);
    words[(0x118 - 0x058) / 4] = image_base.wrapping_add(0x24b90);
    words[(0x124 - 0x058) / 4] = image_base.wrapping_add(0x18fb0);
    words[(0x128 - 0x058) / 4] = image_base.wrapping_add(0x190a0);

    if flag_15c {
        words[(0x230 - 0x058) / 4] = image_base.wrapping_add(0x17b80);
        words[(0x234 - 0x058) / 4] = image_base.wrapping_add(0x17b80);
        words[(0x19c - 0x058) / 4] = image_base.wrapping_add(0x24bb0);
        words[(0x1c0 - 0x058) / 4] = image_base.wrapping_add(0x24f60);
        words[(0x218 - 0x058) / 4] = image_base.wrapping_add(0x1f200);
        words[(0x21c - 0x058) / 4] = image_base.wrapping_add(0x1f2e0);
        words[(0x1b4 - 0x058) / 4] = image_base.wrapping_add(0x1e1e0);
        words[(0x1b8 - 0x058) / 4] = image_base.wrapping_add(0x1e5d0);
        words[(0x1bc - 0x058) / 4] = image_base.wrapping_add(0x1e630);
        words[(0x368 - 0x058) / 4] = image_base.wrapping_add(0x25d70);
        words[(0x364 - 0x058) / 4] = image_base.wrapping_add(0x25d20);
        words[(0x220 - 0x058) / 4] = image_base.wrapping_add(0x25b00);
        words[(0x224 - 0x058) / 4] = image_base.wrapping_add(0x25c00);
        words[(0x228 - 0x058) / 4] = image_base.wrapping_add(0x17890);
        words[(0x22c - 0x058) / 4] = image_base.wrapping_add(0x17ab0);
        words[(0x1a0 - 0x058) / 4] = image_base.wrapping_add(0x24d30);
        words[(0x1a4 - 0x058) / 4] = image_base.wrapping_add(0x24e60);
        words[(0x1a8 - 0x058) / 4] = image_base.wrapping_add(0x24bc0);
        words[(0x1ac - 0x058) / 4] = image_base.wrapping_add(0x24cc0);
        words[(0x1c4 - 0x058) / 4] = image_base.wrapping_add(0x24fe0);
        words[(0x360 - 0x058) / 4] = image_base.wrapping_add(0x257c0);
        words[(0x1e4 - 0x058) / 4] = image_base.wrapping_add(0x172e0);
        words[(0x1e8 - 0x058) / 4] = image_base.wrapping_add(0x17470);
        words[(0x1c8 - 0x058) / 4] = image_base.wrapping_add(0x251c0);
        words[(0x1cc - 0x058) / 4] = image_base.wrapping_add(0x16ca0);
        words[(0x1d0 - 0x058) / 4] = image_base.wrapping_add(0x252c0);
        words[(0x1d4 - 0x058) / 4] = image_base.wrapping_add(0x16e60);
        words[(0x1d8 - 0x058) / 4] = image_base.wrapping_add(0x171f0);
        words[(0x1dc - 0x058) / 4] = image_base.wrapping_add(0x17050);
        words[(0x210 - 0x058) / 4] = image_base.wrapping_add(0x17630);
        words[(0x214 - 0x058) / 4] = image_base.wrapping_add(0x176e0);
        // REP STOSD writes 0x48 words.
        words[(0x238 - 0x058) / 4..=(0x354 - 0x058) / 4].fill(image_base.wrapping_add(0x208d0));
        words[(0x114 - 0x058) / 4] = image_base.wrapping_add(0x25f70);
        words[(0x110 - 0x058) / 4] = image_base.wrapping_add(0x25f70);
    }

    if words[(0x164 - 0x058) / 4] != 0 {
        words[(0x0d0 - 0x058) / 4] = image_base.wrapping_add(0x1b710);
        words[0] = image_base.wrapping_add(0x1b710);
        words[(0x0d4 - 0x058) / 4] = image_base.wrapping_add(0x1b7f0);
        words[(0x05c - 0x058) / 4] = image_base.wrapping_add(0x1b7f0);
        words[(0x0d8 - 0x058) / 4] = image_base.wrapping_add(0x1b8d0);
        words[(0x060 - 0x058) / 4] = image_base.wrapping_add(0x1b8d0);
        words[(0x0e0 - 0x058) / 4] = image_base.wrapping_add(0x1b9d0);
        words[(0x064 - 0x058) / 4] = image_base.wrapping_add(0x1b9d0);
        words[(0x0c8 - 0x058) / 4] = image_base.wrapping_add(0x1bab0);
        words[(0x068 - 0x058) / 4] = image_base.wrapping_add(0x1bab0);
        words[(0x0dc - 0x058) / 4] = image_base.wrapping_add(0x1b960);
        words[(0x078 - 0x058) / 4] = image_base.wrapping_add(0x1b960);
        words[(0x0e4 - 0x058) / 4] = image_base.wrapping_add(0x1ba50);
        words[(0x07c - 0x058) / 4] = image_base.wrapping_add(0x1ba50);
        words[(0x0cc - 0x058) / 4] = image_base.wrapping_add(0x1be00);
        words[(0x0b4 - 0x058) / 4] = image_base.wrapping_add(0x1be00);
        words[(0x0c4 - 0x058) / 4] = image_base.wrapping_add(0x1bfc0);
        words[(0x0c0 - 0x058) / 4] = image_base.wrapping_add(0x1bfc0);
        words[(0x104 - 0x058) / 4] = image_base.wrapping_add(0x1c290);
        words[(0x0f8 - 0x058) / 4] = image_base.wrapping_add(0x1c320);
        words[(0x0f4 - 0x058) / 4] = image_base.wrapping_add(0x1c450);
        words[(0x100 - 0x058) / 4] = image_base.wrapping_add(0x1c3c0);
        words[(0x06c - 0x058) / 4] = image_base.wrapping_add(0x1bb40);
        words[(0x10c - 0x058) / 4] = image_base.wrapping_add(0x1bbf0);
        words[(0x070 - 0x058) / 4] = image_base.wrapping_add(0x1b790);
        words[(0x108 - 0x058) / 4] = image_base.wrapping_add(0x1c220);
        words[(0x074 - 0x058) / 4] = image_base.wrapping_add(0x1b870);
        words[(0x0fc - 0x058) / 4] = image_base.wrapping_add(0x1c4d0);
        words[(0x088 - 0x058) / 4] = image_base.wrapping_add(0x1bcb0);
        words[(0x08c - 0x058) / 4] = image_base.wrapping_add(0x1bd10);
        words[(0x0f0 - 0x058) / 4] = image_base.wrapping_add(0x1c1c0);
        words[(0x0a8 - 0x058) / 4] = image_base.wrapping_add(0x1bdd0);
        words[(0x0ac - 0x058) / 4] = image_base.wrapping_add(0x1bd60);
        words[(0x0ec - 0x058) / 4] = image_base.wrapping_add(0x1c0b0);
        words[(0x0e8 - 0x058) / 4] = image_base.wrapping_add(0x1c0b0);
    }

    let flag_160 = words[(0x160 - 0x058) / 4] != 0;
    if flag_160 {
        words[(0x220 - 0x058) / 4] = image_base.wrapping_add(0x208d0);
        words[(0x224 - 0x058) / 4] = image_base.wrapping_add(0x208d0);
        words[(0x228 - 0x058) / 4] = image_base.wrapping_add(0x208d0);
        words[(0x22c - 0x058) / 4] = image_base.wrapping_add(0x208d0);
        words[(0x230 - 0x058) / 4] = image_base.wrapping_add(0x208d0);
        words[(0x234 - 0x058) / 4] = image_base.wrapping_add(0x208d0);
        words[(0x1f8 - 0x058) / 4] = image_base.wrapping_add(0x1ee50);
        words[(0x1fc - 0x058) / 4] = image_base.wrapping_add(0x1ee50);
        words[(0x250 - 0x058) / 4] = image_base.wrapping_add(0x297a0);
        words[(0x254 - 0x058) / 4] = image_base.wrapping_add(0x297a0);
        words[(0x270 - 0x058) / 4] = image_base.wrapping_add(0x29870);
        words[(0x274 - 0x058) / 4] = image_base.wrapping_add(0x29870);
        words[(0x290 - 0x058) / 4] = image_base.wrapping_add(0x29940);
        words[(0x294 - 0x058) / 4] = image_base.wrapping_add(0x29940);
        words[(0x2b0 - 0x058) / 4] = image_base.wrapping_add(0x29a10);
        words[(0x2b4 - 0x058) / 4] = image_base.wrapping_add(0x29a10);
        words[(0x1a0 - 0x058) / 4] = image_base.wrapping_add(0x261e0);
        words[(0x1a4 - 0x058) / 4] = image_base.wrapping_add(0x26270);
        words[(0x1a8 - 0x058) / 4] = image_base.wrapping_add(0x260c0);
        words[(0x1ac - 0x058) / 4] = image_base.wrapping_add(0x26140);
        words[(0x1c4 - 0x058) / 4] = image_base.wrapping_add(0x263e0);
        words[(0x360 - 0x058) / 4] = image_base.wrapping_add(0x26680);
        words[(0x1e4 - 0x058) / 4] = image_base.wrapping_add(0x20760);
        words[(0x1e8 - 0x058) / 4] = image_base.wrapping_add(0x26620);
        words[(0x1c8 - 0x058) / 4] = image_base.wrapping_add(0x264e0);
        words[(0x1cc - 0x058) / 4] = image_base.wrapping_add(0x26570);
        words[(0x1d0 - 0x058) / 4] = image_base.wrapping_add(0x265a0);
        words[(0x1d4 - 0x058) / 4] = image_base.wrapping_add(0x265e0);
        words[(0x1d8 - 0x058) / 4] = image_base.wrapping_add(0x26350);
        words[(0x1dc - 0x058) / 4] = image_base.wrapping_add(0x263b0);
        words[(0x210 - 0x058) / 4] = image_base.wrapping_add(0x2a3a0);
        words[(0x214 - 0x058) / 4] = image_base.wrapping_add(0x2a410);
        words[(0x1b0 - 0x058) / 4] = image_base.wrapping_add(0x261a0);
        words[(0x204 - 0x058) / 4] = image_base.wrapping_add(0x1ead0);
        words[(0x208 - 0x058) / 4] = image_base.wrapping_add(0x1eb60);
        words[(0x20c - 0x058) / 4] = image_base.wrapping_add(0x1ebf0);
        words[(0x1ec - 0x058) / 4] = image_base.wrapping_add(0x1ec90);
        words[(0x1f0 - 0x058) / 4] = image_base.wrapping_add(0x1edf0);
        words[(0x1f4 - 0x058) / 4] = image_base.wrapping_add(0x1ece0);
        words[(0x1e0 - 0x058) / 4] = image_base.wrapping_add(0x1ed30);
        words[(0x238 - 0x058) / 4] = image_base.wrapping_add(0x26730);
        words[(0x23c - 0x058) / 4] = image_base.wrapping_add(0x26fb0);
        words[(0x240 - 0x058) / 4] = image_base.wrapping_add(0x27530);
        words[(0x244 - 0x058) / 4] = image_base.wrapping_add(0x27fb0);
        words[(0x248 - 0x058) / 4] = image_base.wrapping_add(0x28730);
        words[(0x24c - 0x058) / 4] = image_base.wrapping_add(0x291a0);
        words[(0x258 - 0x058) / 4] = image_base.wrapping_add(0x26840);
        words[(0x25c - 0x058) / 4] = image_base.wrapping_add(0x27060);
        words[(0x260 - 0x058) / 4] = image_base.wrapping_add(0x27680);
        words[(0x264 - 0x058) / 4] = image_base.wrapping_add(0x280a0);
        words[(0x268 - 0x058) / 4] = image_base.wrapping_add(0x28880);
        words[(0x26c - 0x058) / 4] = image_base.wrapping_add(0x29260);
        words[(0x278 - 0x058) / 4] = image_base.wrapping_add(0x26950);
        words[(0x27c - 0x058) / 4] = image_base.wrapping_add(0x27110);
        words[(0x280 - 0x058) / 4] = image_base.wrapping_add(0x277d0);
        words[(0x284 - 0x058) / 4] = image_base.wrapping_add(0x28190);
        words[(0x288 - 0x058) / 4] = image_base.wrapping_add(0x289d0);
        words[(0x28c - 0x058) / 4] = image_base.wrapping_add(0x29320);
        words[(0x298 - 0x058) / 4] = image_base.wrapping_add(0x26a60);
        words[(0x29c - 0x058) / 4] = image_base.wrapping_add(0x271c0);
        words[(0x2a0 - 0x058) / 4] = image_base.wrapping_add(0x27920);
        words[(0x2a4 - 0x058) / 4] = image_base.wrapping_add(0x28280);
        words[(0x2a8 - 0x058) / 4] = image_base.wrapping_add(0x28b20);
        words[(0x2ac - 0x058) / 4] = image_base.wrapping_add(0x293e0);
        words[(0x2b8 - 0x058) / 4] = image_base.wrapping_add(0x26b70);
        words[(0x2bc - 0x058) / 4] = image_base.wrapping_add(0x27270);
        words[(0x2c0 - 0x058) / 4] = image_base.wrapping_add(0x27a70);
        words[(0x2c4 - 0x058) / 4] = image_base.wrapping_add(0x28370);
        words[(0x2c8 - 0x058) / 4] = image_base.wrapping_add(0x28c70);
        words[(0x2cc - 0x058) / 4] = image_base.wrapping_add(0x294a0);
        words[(0x2d0 - 0x058) / 4] = image_base.wrapping_add(0x29ae0);
        words[(0x2d4 - 0x058) / 4] = image_base.wrapping_add(0x29ae0);
        words[(0x2d8 - 0x058) / 4] = image_base.wrapping_add(0x26c80);
        words[(0x2dc - 0x058) / 4] = image_base.wrapping_add(0x27320);
        words[(0x2e0 - 0x058) / 4] = image_base.wrapping_add(0x27bc0);
        words[(0x2f0 - 0x058) / 4] = image_base.wrapping_add(0x29bb0);
        words[(0x2f4 - 0x058) / 4] = image_base.wrapping_add(0x29bb0);
        words[(0x310 - 0x058) / 4] = image_base.wrapping_add(0x29c80);
        words[(0x314 - 0x058) / 4] = image_base.wrapping_add(0x29c80);
        words[(0x330 - 0x058) / 4] = image_base.wrapping_add(0x29d50);
        words[(0x334 - 0x058) / 4] = image_base.wrapping_add(0x29d50);
        words[(0x350 - 0x058) / 4] = image_base.wrapping_add(0x2a2d0);
        words[(0x354 - 0x058) / 4] = image_base.wrapping_add(0x2a2d0);
        words[(0x0d0 - 0x058) / 4] = image_base.wrapping_add(0x1f630);
        words[0] = image_base.wrapping_add(0x1f630);
        words[(0x0d4 - 0x058) / 4] = image_base.wrapping_add(0x1f710);
        words[(0x05c - 0x058) / 4] = image_base.wrapping_add(0x1f710);
        words[(0x0d8 - 0x058) / 4] = image_base.wrapping_add(0x1f7e0);
        words[(0x060 - 0x058) / 4] = image_base.wrapping_add(0x1f7e0);
        words[(0x0e0 - 0x058) / 4] = image_base.wrapping_add(0x1f8a0);
        words[(0x064 - 0x058) / 4] = image_base.wrapping_add(0x1f8a0);
        words[(0x0c8 - 0x058) / 4] = image_base.wrapping_add(0x1faa0);
        words[(0x068 - 0x058) / 4] = image_base.wrapping_add(0x1faa0);
        words[(0x0dc - 0x058) / 4] = image_base.wrapping_add(0x1f850);
        words[(0x078 - 0x058) / 4] = image_base.wrapping_add(0x1f850);
        words[(0x0e4 - 0x058) / 4] = image_base.wrapping_add(0x1f910);
        words[(0x07c - 0x058) / 4] = image_base.wrapping_add(0x1f910);
        words[(0x0b0 - 0x058) / 4] = image_base.wrapping_add(0x14630);
        words[(0x09c - 0x058) / 4] = image_base.wrapping_add(0x14630);
        words[(0x2e4 - 0x058) / 4] = image_base.wrapping_add(0x28460);
        words[(0x2e8 - 0x058) / 4] = image_base.wrapping_add(0x28dc0);
        words[(0x2ec - 0x058) / 4] = image_base.wrapping_add(0x29560);
        words[(0x2f8 - 0x058) / 4] = image_base.wrapping_add(0x26d90);
        words[(0x2fc - 0x058) / 4] = image_base.wrapping_add(0x273d0);
        words[(0x300 - 0x058) / 4] = image_base.wrapping_add(0x27d10);
        words[(0x304 - 0x058) / 4] = image_base.wrapping_add(0x28550);
        words[(0x308 - 0x058) / 4] = image_base.wrapping_add(0x28f10);
        words[(0x30c - 0x058) / 4] = image_base.wrapping_add(0x29620);
        words[(0x318 - 0x058) / 4] = image_base.wrapping_add(0x26ea0);
        words[(0x31c - 0x058) / 4] = image_base.wrapping_add(0x27480);
        words[(0x320 - 0x058) / 4] = image_base.wrapping_add(0x27e60);
        words[(0x324 - 0x058) / 4] = image_base.wrapping_add(0x28640);
        words[(0x328 - 0x058) / 4] = image_base.wrapping_add(0x29060);
        words[(0x32c - 0x058) / 4] = image_base.wrapping_add(0x296e0);
        words[(0x338 - 0x058) / 4] = image_base.wrapping_add(0x29e20);
        words[(0x33c - 0x058) / 4] = image_base.wrapping_add(0x29ec0);
        words[(0x340 - 0x058) / 4] = image_base.wrapping_add(0x29f70);
        words[(0x344 - 0x058) / 4] = image_base.wrapping_add(0x2a060);
        words[(0x348 - 0x058) / 4] = image_base.wrapping_add(0x2a150);
        words[(0x34c - 0x058) / 4] = image_base.wrapping_add(0x2a210);
        words[(0x104 - 0x058) / 4] = image_base.wrapping_add(0x15360);
        words[(0x0f8 - 0x058) / 4] = image_base.wrapping_add(0x153e0);
        words[(0x100 - 0x058) / 4] = image_base.wrapping_add(0x15460);
        words[(0x06c - 0x058) / 4] = image_base.wrapping_add(0x1f960);
        words[(0x10c - 0x058) / 4] = image_base.wrapping_add(0x1fa00);
        words[(0x070 - 0x058) / 4] = image_base.wrapping_add(0x1f6b0);
        words[(0x108 - 0x058) / 4] = image_base.wrapping_add(0x15300);
        words[(0x074 - 0x058) / 4] = image_base.wrapping_add(0x1f790);
        words[(0x0f4 - 0x058) / 4] = image_base.wrapping_add(0x154e0);
        words[(0x0fc - 0x058) / 4] = image_base.wrapping_add(0x15540);
        words[(0x088 - 0x058) / 4] = image_base.wrapping_add(0x1fe60);
        words[(0x08c - 0x058) / 4] = image_base.wrapping_add(0x1fdd0);
        words[(0x0f0 - 0x058) / 4] = image_base.wrapping_add(0x20000);
        words[(0x098 - 0x058) / 4] = image_base.wrapping_add(0x14330);
        words[(0x090 - 0x058) / 4] = image_base.wrapping_add(0x14540);
        words[(0x094 - 0x058) / 4] = image_base.wrapping_add(0x14450);
        words[(0x0a0 - 0x058) / 4] = image_base.wrapping_add(0x14b40);
        words[(0x0a4 - 0x058) / 4] = image_base.wrapping_add(0x14750);
        words[(0x11c - 0x058) / 4] = image_base.wrapping_add(0x14e10);
        words[(0x120 - 0x058) / 4] = image_base.wrapping_add(0x14940);
        words[(0x0a8 - 0x058) / 4] = image_base.wrapping_add(0x1ffc0);
        words[(0x0ac - 0x058) / 4] = image_base.wrapping_add(0x1ff10);
        words[(0x0cc - 0x058) / 4] = image_base.wrapping_add(0x1fbe0);
        words[(0x0b4 - 0x058) / 4] = image_base.wrapping_add(0x1fbe0);
        words[(0x0b8 - 0x058) / 4] = image_base.wrapping_add(0x15120);
        words[(0x0bc - 0x058) / 4] = image_base.wrapping_add(0x151d0);
        words[(0x118 - 0x058) / 4] = image_base.wrapping_add(0x2a4b0);
    }

    if flag_15c && flag_160 {
        words[(0x230 - 0x058) / 4] = image_base.wrapping_add(0x14260);
        words[(0x234 - 0x058) / 4] = image_base.wrapping_add(0x14260);
        words[(0x220 - 0x058) / 4] = image_base.wrapping_add(0x1f3e0);
        words[(0x224 - 0x058) / 4] = image_base.wrapping_add(0x1f500);
        words[(0x228 - 0x058) / 4] = image_base.wrapping_add(0x13f70);
        words[(0x22c - 0x058) / 4] = image_base.wrapping_add(0x14190);
        words[(0x1a0 - 0x058) / 4] = image_base.wrapping_add(0x1e3b0);
        words[(0x1a4 - 0x058) / 4] = image_base.wrapping_add(0x1e4e0);
        words[(0x1a8 - 0x058) / 4] = image_base.wrapping_add(0x1e240);
        words[(0x1ac - 0x058) / 4] = image_base.wrapping_add(0x1e340);
        words[(0x1c4 - 0x058) / 4] = image_base.wrapping_add(0x1e690);
        words[(0x360 - 0x058) / 4] = image_base.wrapping_add(0x1eeb0);
        words[(0x1e4 - 0x058) / 4] = image_base.wrapping_add(0x139a0);
        words[(0x1e8 - 0x058) / 4] = image_base.wrapping_add(0x13b30);
        words[(0x1c8 - 0x058) / 4] = image_base.wrapping_add(0x1e880);
        words[(0x1cc - 0x058) / 4] = image_base.wrapping_add(0x13360);
        words[(0x1d0 - 0x058) / 4] = image_base.wrapping_add(0x1e990);
        words[(0x1d4 - 0x058) / 4] = image_base.wrapping_add(0x13520);
        words[(0x1d8 - 0x058) / 4] = image_base.wrapping_add(0x138b0);
        words[(0x1dc - 0x058) / 4] = image_base.wrapping_add(0x13710);
        words[(0x210 - 0x058) / 4] = image_base.wrapping_add(0x13d00);
        words[(0x214 - 0x058) / 4] = image_base.wrapping_add(0x13db0);
        words[(0x114 - 0x058) / 4] = image_base.wrapping_add(0x20090);
        words[(0x110 - 0x058) / 4] = image_base.wrapping_add(0x20090);
        words[(0x124 - 0x058) / 4] = image_base.wrapping_add(0x155a0);
        words[(0x128 - 0x058) / 4] = image_base.wrapping_add(0x15690);
    }

    if words[(0x168 - 0x058) / 4] == 0 {
        return 0;
    }
    let flag_16c = words[(0x16c - 0x058) / 4] != 0;
    words[(0x364 - 0x058) / 4] = image_base.wrapping_add(0x1d640);
    if flag_16c {
        words[(0x0ac - 0x058) / 4] = image_base.wrapping_add(0x1d940);
        words[(0x0f0 - 0x058) / 4] = image_base.wrapping_add(0x1dfa0);
        words[(0x08c - 0x058) / 4] = image_base.wrapping_add(0x1d7f0);
        words[(0x088 - 0x058) / 4] = image_base.wrapping_add(0x1d750);
        words[(0x0fc - 0x058) / 4] = image_base.wrapping_add(0x1cb20);
        words[(0x07c - 0x058) / 4] = image_base.wrapping_add(0x1ca40);
        words[(0x0e4 - 0x058) / 4] = image_base.wrapping_add(0x1ca90);
        words[(0x100 - 0x058) / 4] = image_base.wrapping_add(0x1c930);
        words[(0x064 - 0x058) / 4] = image_base.wrapping_add(0x1c7d0);
        words[(0x0e0 - 0x058) / 4] = image_base.wrapping_add(0x1c840);
        words[(0x0f4 - 0x058) / 4] = image_base.wrapping_add(0x1cfc0);
        words[(0x078 - 0x058) / 4] = image_base.wrapping_add(0x1d030);
        words[(0x0dc - 0x058) / 4] = image_base.wrapping_add(0x1d090);
        words[(0x0f8 - 0x058) / 4] = image_base.wrapping_add(0x1ce00);
        words[(0x060 - 0x058) / 4] = image_base.wrapping_add(0x1cc70);
        words[(0x0d8 - 0x058) / 4] = image_base.wrapping_add(0x1ccf0);
        words[(0x0c0 - 0x058) / 4] = image_base.wrapping_add(0x1dcf0);
        words[(0x0c4 - 0x058) / 4] = image_base.wrapping_add(0x1dd70);
    } else {
        words[(0x0ac - 0x058) / 4] = image_base.wrapping_add(0x1d8f0);
        words[(0x0f0 - 0x058) / 4] = image_base.wrapping_add(0x1df50);
        words[(0x08c - 0x058) / 4] = image_base.wrapping_add(0x1d7b0);
        words[(0x088 - 0x058) / 4] = image_base.wrapping_add(0x1d6f0);
        words[(0x0fc - 0x058) / 4] = image_base.wrapping_add(0x1cad0);
        words[(0x07c - 0x058) / 4] = image_base.wrapping_add(0x1c9b0);
        words[(0x0e4 - 0x058) / 4] = image_base.wrapping_add(0x1ca00);
        words[(0x100 - 0x058) / 4] = image_base.wrapping_add(0x1c8b0);
        words[(0x064 - 0x058) / 4] = image_base.wrapping_add(0x1c6f0);
        words[(0x0e0 - 0x058) / 4] = image_base.wrapping_add(0x1c760);
        words[(0x0f4 - 0x058) / 4] = image_base.wrapping_add(0x1cf50);
        words[(0x078 - 0x058) / 4] = image_base.wrapping_add(0x1ce90);
        words[(0x0dc - 0x058) / 4] = image_base.wrapping_add(0x1cef0);
        words[(0x0f8 - 0x058) / 4] = image_base.wrapping_add(0x1cd70);
        words[(0x060 - 0x058) / 4] = image_base.wrapping_add(0x1cb70);
        words[(0x0d8 - 0x058) / 4] = image_base.wrapping_add(0x1cbf0);
        words[(0x0c0 - 0x058) / 4] = image_base.wrapping_add(0x1dbf0);
        words[(0x0c4 - 0x058) / 4] = image_base.wrapping_add(0x1dc70);
    }
    words[0] = image_base.wrapping_add(0x1d1f0);
    words[(0x0d0 - 0x058) / 4] = image_base.wrapping_add(0x1d280);
    words[(0x104 - 0x058) / 4] = image_base.wrapping_add(0x1d310);
    words[(0x05c - 0x058) / 4] = image_base.wrapping_add(0x1d0e0);
    words[(0x0d4 - 0x058) / 4] = image_base.wrapping_add(0x1d170);
    words[(0x068 - 0x058) / 4] = image_base.wrapping_add(0x1c540);
    words[(0x0c8 - 0x058) / 4] = image_base.wrapping_add(0x1c620);
    words[(0x06c - 0x058) / 4] = image_base.wrapping_add(0x1d4b0);
    words[(0x10c - 0x058) / 4] = image_base.wrapping_add(0x1d560);
    words[(0x080 - 0x058) / 4] = image_base.wrapping_add(0x1d690);
    words[(0x084 - 0x058) / 4] = image_base.wrapping_add(0x1d6d0);
    words[(0x098 - 0x058) / 4] = image_base.wrapping_add(0x15c20);
    words[(0x090 - 0x058) / 4] = image_base.wrapping_add(0x1d830);
    words[(0x09c - 0x058) / 4] = image_base.wrapping_add(0x15d80);
    words[(0x0b0 - 0x058) / 4] = image_base.wrapping_add(0x15d80);
    words[(0x0a0 - 0x058) / 4] = image_base.wrapping_add(0x16230);
    words[(0x0a4 - 0x058) / 4] = image_base.wrapping_add(0x15e90);
    words[(0x11c - 0x058) / 4] = image_base.wrapping_add(0x164f0);
    words[(0x120 - 0x058) / 4] = image_base.wrapping_add(0x16070);
    words[(0x0a8 - 0x058) / 4] = image_base.wrapping_add(0x1d980);
    words[(0x0b4 - 0x058) / 4] = image_base.wrapping_add(0x1d9a0);
    words[(0x0cc - 0x058) / 4] = image_base.wrapping_add(0x1dac0);
    words[(0x0b8 - 0x058) / 4] = image_base.wrapping_add(0x15120);
    words[(0x0bc - 0x058) / 4] = image_base.wrapping_add(0x167c0);
    words[(0x0e8 - 0x058) / 4] = image_base.wrapping_add(0x1ddf0);
    words[(0x0ec - 0x058) / 4] = image_base.wrapping_add(0x1dea0);
    words[(0x110 - 0x058) / 4] = image_base.wrapping_add(0x1dff0);
    words[(0x114 - 0x058) / 4] = image_base.wrapping_add(0x1e040);
    words[(0x124 - 0x058) / 4] = image_base.wrapping_add(0x1e130);
    words[(0x128 - 0x058) / 4] = image_base.wrapping_add(0x1e080);
    image_base.wrapping_add(0x15d80)
}

/// Ngi32.dll RVA 0x4470. Returns processor support even when disabled.
pub fn ngi_mmx(words: &mut [u32; 197], image_base: u32, enabled: u32) -> u32 {
    let features = words[(0x158 - 0x058) / 4];
    if words[(0x170 - 0x058) / 4] == 0 {
        if features & (1 << 15) != 0 {
            words[(0x15c - 0x058) / 4] = 1;
            if enabled == 0 {
                words[(0x15c - 0x058) / 4] = 0;
            }
        } else {
            words[(0x15c - 0x058) / 4] = 0;
        }
    }
    init_dispatch(words, image_base);
    (features >> 15) & 1
}

/// Ngi32.dll RVA 0x44c0. Returns processor support even when disabled.
pub fn ngi_katmai(words: &mut [u32; 197], image_base: u32, enabled: u32) -> u32 {
    if words[(0x170 - 0x058) / 4] == 0 {
        if words[(0x158 - 0x058) / 4] & (1 << 24) != 0 {
            words[(0x168 - 0x058) / 4] = 1;
            if enabled == 0 {
                words[(0x168 - 0x058) / 4] = 0;
            }
        } else {
            words[(0x168 - 0x058) / 4] = 0;
        }
    }
    init_dispatch(words, image_base);
    words[(0x158 - 0x058) / 4].to_le_bytes()[3] as u32 & 1
}

/// Ngi32.dll RVA 0x4510. Returns processor support even when disabled.
pub fn ngi_ppro(words: &mut [u32; 197], image_base: u32, enabled: u32) -> u32 {
    let features = words[(0x158 - 0x058) / 4];
    if words[(0x170 - 0x058) / 4] == 0 {
        if features & (1 << 18) != 0 {
            words[(0x160 - 0x058) / 4] = 1;
            if enabled == 0 {
                words[(0x160 - 0x058) / 4] = 0;
            }
        } else {
            words[(0x160 - 0x058) / 4] = 0;
        }
    }
    init_dispatch(words, image_base);
    (features >> 18) & 1
}

/// Ngi32.dll RVA 0x4560. Returns processor support even when disabled.
pub fn ngi_3d_now(words: &mut [u32; 197], image_base: u32, enabled: u32) -> u32 {
    let features = words[(0x158 - 0x058) / 4];
    if words[(0x170 - 0x058) / 4] == 0 {
        if features & (1 << 23) != 0 {
            words[(0x164 - 0x058) / 4] = 1;
            if enabled == 0 {
                words[(0x164 - 0x058) / 4] = 0;
            }
        } else {
            words[(0x164 - 0x058) / 4] = 0;
        }
    }
    init_dispatch(words, image_base);
    (features >> 23) & 1
}

/// Ngi32.dll RVA 0x45f0. The scaled 32-bit index must address the supplied globals.
pub fn ni_get_proc_address(words: &[u32; 197], index: u32) -> u32 {
    words[(index.wrapping_mul(4) / 4) as usize]
}

/// Ngi32.dll RVA 0x1b6b0. Each ADD ECX,ECX tests the next bit via carry.
pub fn leading_zeros_bits_8_to_4(value: u32) -> u32 {
    let ecx = value << 23;
    let (ecx, carry) = ecx.overflowing_add(ecx);
    if carry {
        return 0;
    }
    let (ecx, carry) = ecx.overflowing_add(ecx);
    if carry {
        return 1;
    }
    let (ecx, carry) = ecx.overflowing_add(ecx);
    if carry {
        return 2;
    }
    let (ecx, carry) = ecx.overflowing_add(ecx);
    if carry {
        return 3;
    }
    let (_, carry) = ecx.overflowing_add(ecx);
    if carry {
        return 4;
    }
    5
}
