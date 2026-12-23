use fparkan_x87::ngi32::create::RENDERER_VTABLE;
use fparkan_x87::ngi32::driver::Heap;

// Terrain.dll RVA 0x2a620, CShade::InitAlphaBlendModeTranslateTable.
pub(super) fn init_blend_2a620<C>(
    ctx: &mut C,
    heap: fn(&mut C) -> &mut Heap,
    this: u32,
    renderer: u32,
    mut blend: impl FnMut(&mut C, u32, u32) -> u32,
    mut report: impl FnMut(&mut C, [u32; 3]),
) -> u32 {
    assert_eq!(
        heap(ctx).word(renderer, 0x2a62a),
        RENDERER_VTABLE,
        "Terrain.dll RVA 0x2a631: invalid renderer vtable"
    );
    if blend(ctx, renderer, 0) == 0 {
        report(ctx, [0x6a3fc, 0x6c17c, 0x6c1a8]);
    }
    heap(ctx).set_word(this.wrapping_add(0xc00), 4, 0x2a659);
    heap(ctx).set_word(this.wrapping_add(0xc04), 2, 0x2a663);
    heap(ctx).set_word(this.wrapping_add(0xc08), 3, 0x2a66d);
    heap(ctx).set_word(this.wrapping_add(0xc0c), 5, 0x2a677);
    heap(ctx).set_word(this.wrapping_add(0xbfc), 0, 0x2a67d);
    let mut prev = 0;
    let mut addr = this.wrapping_add(0xbfc);
    let mut eax = 0;
    for _ in 0..5 {
        assert_eq!(
            heap(ctx).word(renderer, 0x2a681),
            RENDERER_VTABLE,
            "Terrain.dll RVA 0x2a688: invalid renderer vtable"
        );
        let id = heap(ctx).word(addr, 0x2a684);
        eax = blend(ctx, renderer, id);
        if eax != 0 {
            prev = heap(ctx).word(addr, 0x2a68f);
        } else {
            heap(ctx).set_word(addr, prev, 0x2a693);
        }
        addr = addr.wrapping_add(4);
    }
    eax
}

// Terrain.dll RVA 0x27770, CShade::ConfigureTextureAndAlphaBlendModes.
pub(super) fn configure_27770<C>(
    ctx: &mut C,
    heap: fn(&mut C) -> &mut Heap,
    this: u32,
    _parameter: u32,
    blend: impl FnMut(&mut C, u32, u32) -> u32,
    mut technique: impl FnMut(&mut C, u32, u32) -> u32,
    mut report: impl FnMut(&mut C, [u32; 3]),
) -> u32 {
    let renderer = heap(ctx).word(this.wrapping_add(0xc9c), 0x27773);
    init_blend_2a620(ctx, heap, this, renderer, blend, &mut report);

    let r = heap(ctx).word(this.wrapping_add(0xc9c), 0x2777f);
    assert_eq!(
        heap(ctx).word(r, 0x2778a),
        RENDERER_VTABLE,
        "Terrain.dll RVA 0x2778c: invalid renderer vtable"
    );
    if technique(ctx, r, 1) == 0 {
        report(ctx, [0x6a3fc, 0x6bf10, 0x6bf3c]);
    }
    let r = heap(ctx).word(this.wrapping_add(0xc9c), 0x277a7);
    heap(ctx).set_word(this.wrapping_add(0x1924), 1, 0x277ad);
    assert_eq!(
        heap(ctx).word(r, 0x277bc),
        RENDERER_VTABLE,
        "Terrain.dll RVA 0x277be: invalid renderer vtable"
    );
    if technique(ctx, r, 7) == 0 {
        heap(ctx).set_word(this.wrapping_add(0x1920), 1, 0x277c5);
    } else {
        heap(ctx).set_word(this.wrapping_add(0x1920), 7, 0x277d1);
    }
    let r = heap(ctx).word(this.wrapping_add(0xc9c), 0x277db);
    assert_eq!(
        heap(ctx).word(r, 0x277e6),
        RENDERER_VTABLE,
        "Terrain.dll RVA 0x277e8: invalid renderer vtable"
    );
    if technique(ctx, r, 2) != 0 {
        heap(ctx).set_word(this.wrapping_add(0x1928), 2, 0x277ef);
    } else {
        let value = heap(ctx).word(this.wrapping_add(0x1924), 0x277fb);
        heap(ctx).set_word(this.wrapping_add(0x1928), value, 0x27801);
    }
    let r = heap(ctx).word(this.wrapping_add(0xc9c), 0x27807);
    assert_eq!(
        heap(ctx).word(r, 0x27812),
        RENDERER_VTABLE,
        "Terrain.dll RVA 0x27814: invalid renderer vtable"
    );
    let a = technique(ctx, r, 2);
    let r = heap(ctx).word(this.wrapping_add(0xc9c), 0x27817);
    heap(ctx).set_word(this.wrapping_add(0x192c), 1 + u32::from(a != 0), 0x27829);
    assert_eq!(
        heap(ctx).word(r, 0x2782f),
        RENDERER_VTABLE,
        "Terrain.dll RVA 0x27831: invalid renderer vtable"
    );
    let b = technique(ctx, r, 3);
    heap(ctx).set_word(this.wrapping_add(0x1918), b, 0x27836);
    let v = if b != 0 {
        heap(ctx).word(this.wrapping_add(0xbfc), 0x2783e)
    } else {
        heap(ctx).word(this.wrapping_add(0xc08), 0x27846)
    };
    let r = heap(ctx).word(this.wrapping_add(0xc9c), 0x2784c);
    heap(ctx).set_word(this.wrapping_add(0xbf4), v, 0x27852);
    assert_eq!(
        heap(ctx).word(r, 0x2785d),
        RENDERER_VTABLE,
        "Terrain.dll RVA 0x2785f: invalid renderer vtable"
    );
    let c = technique(ctx, r, 6);
    let r = heap(ctx).word(this.wrapping_add(0xc9c), 0x27862);
    heap(ctx).set_word(this.wrapping_add(0x191c), c, 0x27868);
    assert_eq!(
        heap(ctx).word(r, 0x27873),
        RENDERER_VTABLE,
        "Terrain.dll RVA 0x27875: invalid renderer vtable"
    );
    let d = technique(ctx, r, 9);
    let tmp = heap(ctx).word(this.wrapping_add(0x1920), 0x27878);
    heap(ctx).set_byte(this.wrapping_add(0xbd8), u8::from(d != 0), 0x27883);
    heap(ctx).set_word(this.wrapping_add(0xbe4), tmp, 0x27889);
    let tmp = heap(ctx).word(this.wrapping_add(0xc00), 0x2788f);
    heap(ctx).set_word(this.wrapping_add(0xbe8), tmp, 0x27895);
    let tmp = heap(ctx).word(this.wrapping_add(0xc0c), 0x2789b);
    heap(ctx).set_word(this.wrapping_add(0x1930), tmp, 0x278a3);
    if d != 0 {
        heap(ctx).set_word(this.wrapping_add(0xbdc), 9, 0x278ab);
        let tmp = heap(ctx).word(this.wrapping_add(0xc00), 0x278b5);
        heap(ctx).set_word(this.wrapping_add(0xbe0), tmp, 0x278bb);
    }
    let eax = heap(ctx).word(this.wrapping_add(0xc00), 0x278c1);
    heap(ctx).set_word(this.wrapping_add(0xbf0), eax, 0x278c7);
    let tmp = heap(ctx).word(this.wrapping_add(0xc00), 0x278cd);
    heap(ctx).set_word(this.wrapping_add(0xbf8), tmp, 0x278d3);
    eax
}
