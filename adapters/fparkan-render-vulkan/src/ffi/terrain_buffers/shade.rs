use fparkan_terrain::{
    shade_frame::{apply_settings_2a6f0, construct_page_281f0},
    shade_lights::{construct_27bf6, destroy_284f9, selection},
    shader::lifetime::query_2d390,
};
use fparkan_x87::ngi32::create::renderer_ref;
use fparkan_x87::ngi32::driver::{delete_block, new_block, Heap};
use fparkan_x87::ngi32::render::{blend_supported_7020, technique_available_8940};

use super::{Dx7, Ngi};
mod atlas;
pub(in crate::ffi) mod mask;
mod modes;
mod water;

// Terrain.dll RVA 0x27720, GetShade.
pub(in crate::ffi) fn get_shade_27720<C>(
    ctx: &mut C,
    parts: fn(&mut C) -> (&mut Ngi, &mut Dx7),
    ctor: impl FnOnce(&mut C, u32, u32) -> Result<u32, String>,
) -> Result<u32, String> {
    let (ngi, dx7) = parts(ctx);
    if ngi.terrain_buffers.shade_flag_72048 != 0 {
        return Ok(ngi.terrain_buffers.shade_71f78);
    }
    ngi.terrain_buffers.shade_flag_72048 = 1;
    let this = new_block(&mut ngi.heap, dx7, 0x1950, 0x2773e);
    let eax = if this == 0 { 0 } else { ctor(ctx, this, 0)? };
    parts(ctx).0.terrain_buffers.shade_71f78 = eax;
    Ok(eax)
}

// Terrain.dll RVA 0x28790, CShade QueryInterface slot 0.
pub(in crate::ffi) fn query_28790(
    heap: &Heap,
    this: u32,
    id: u32,
    out: &mut u32,
    query: impl FnOnce(u32, u32, &mut u32) -> u32,
) -> u32 {
    let outer = heap.word(this.wrapping_add(0xc10), 0x28792);
    if outer != 0 {
        return query(outer, id, out);
    }
    if id > 0x21 {
        return 0;
    }
    *out = match id {
        0 | 0xf => this,
        0xc => {
            if this == 0 {
                0
            } else {
                this.wrapping_add(8)
            }
        }
        0xd => heap.word(this.wrapping_add(0xc14), 0x28808),
        0x21 => {
            if this == 0 {
                0
            } else {
                this.wrapping_add(4)
            }
        }
        _ => return 0,
    };
    1
}

// Terrain.dll RVA 0x28860, CShade slot +4.
pub(in crate::ffi) fn release_shade_28860<C>(
    ctx: &mut C,
    parts: fn(&mut C) -> (&mut Ngi, &mut Dx7),
    this: u32,
    dtor: impl FnOnce(&mut C, u32) -> Result<(), String>,
) -> Result<u32, String> {
    parts(ctx).0.terrain_buffers.shade_flag_72048 = 0;
    if this != 0 {
        dtor(ctx, this)?;
        let (ngi, dx7) = parts(ctx);
        delete_block(&mut ngi.heap, dx7, this, 0x28877);
    }
    Ok(0)
}

// Terrain.dll RVA 0x278e0 @0x27d48..0x27d7f, shader component and settings.
pub(in crate::ffi) fn load_shade_shader_27d48(
    ngi: &mut Ngi,
    dx7: &mut Dx7,
    this: u32,
    mut temp2: Option<u32>,
) -> (u32, u32) {
    let base = ngi.load_shader_14980(dx7, &mut temp2);
    assert_ne!(base, 0, "Terrain.dll RVA 0x27d53: null shader object");
    assert_eq!(
        ngi.heap.word(base, 0x27d53),
        0x100652a4,
        "Terrain.dll RVA 0x27d63: unsupported shader vtable"
    );
    let mut out = 0;
    if query_2d390(base, 4, Some(&mut out)) != 0 {
        ngi.heap.set_word(this.wrapping_add(0xbd0), out, 0x27d63);
    } else {
        eprintln!("Terrain.dll RVA 0x27d78 -> 0x4fe60: Unable to load Shader component in CShade::CShade(), TERRAIN.DLL");
    }
    let mut desc = [0; 12];
    desc[2] = super::components::SETTINGS_ESP.wrapping_add(0x40);
    let mut temp = [0; 12];
    let slot = temp2.expect("Terrain.dll RVA 0x27d7f: missing incoming shader stack word");
    temp[2] = slot;
    let (eax, edx) = apply_settings_2a6f0(
        &mut ngi.terrain_view.stack,
        &mut ngi.heap,
        this,
        &ngi.terrain_buffers.settings_72c34,
        &mut desc,
        &mut temp,
    );
    let stack = &ngi.terrain_view.stack;
    eprintln!(
        "ngi32_coverage terrain_shader_settings shade={this:08x} object={base:08x} interface={out:08x} slot={slot:08x} flags={:08x} eax={eax:08x} edx={edx:08x} sw={:04x} tags={:04x}",
        temp[2], stack.status, stack.tags
    );
    (eax, edx)
}

// Terrain.dll RVA 0x2fe60, CShade atlas initialization through 0x301bf.
fn init_atlas_2fe60(heap: &mut Heap, this: u32) {
    for i in 0..=6u16 {
        let p = this.wrapping_add(0x161a + 6 * u32::from(i));
        heap.bytes_mut(p.wrapping_sub(2), 0x2fe8e)[..2].copy_from_slice(&0u16.to_le_bytes());
        heap.bytes_mut(p, 0x2fe92)[..2].copy_from_slice(&(i + 1).to_le_bytes());
        heap.bytes_mut(p.wrapping_add(2), 0x2fe98)[..2].copy_from_slice(&(i + 2).to_le_bytes());
    }
    heap.set_word(this.wrapping_add(0xd38), 0, 0x2ff63);
}

// Terrain.dll RVA 0x278e0, CShade constructor (represented fields and calls).
// Profile registration @0x27aa0 and the
// renderer slot +0xc @0x27dcc, atlas creation @0x27e0a after 0x301bf
// (including the texture call @0x301fc), the constructor of 0x71f7c
// and unrepresented fields (including the MatManager at +0xc14)
// remain outside this port.
pub(in crate::ffi) fn construct_shade_278e0<C>(
    ctx: &mut C,
    parts: fn(&mut C) -> (&mut Ngi, &mut Dx7),
    this: u32,
    outer: u32,
    temp2: Option<u32>,
    seed: impl FnOnce(),
    load: impl FnOnce(&mut C, u32) -> Result<(), String>,
    release_material: impl FnOnce(&mut C) -> Result<(), String>,
) -> Result<u32, String> {
    let (ngi, dx7) = parts(ctx);
    let words = ngi
        .heap
        .blocks
        .get_mut(&this)
        .expect("Terrain.dll RVA 0x278e0: missing CShade allocation");
    let stack = &mut ngi.terrain_view.stack;
    mask::init_278e0_prefix(words, this, stack);
    eprintln!(
        "ngi32_coverage terrain_mask_init shade={this:08x} ptr0={:08x} ptr1={:08x} ptr2={:08x} clip0={:08x} clip1={:08x} clip2={:08x} tan={:08x} sw={:04x} tags={:04x}",
        words[0x14 / 4], words[0x330 / 4], words[0x524 / 4],
        words[0x76c / 4], words[0x960 / 4], words[0xb54 / 4], words[0xac / 4],
        stack.status, stack.tags
    );
    // 0x27ac9..0x27b0a: construct the 28 pages, then clear their first words.
    let first = this.wrapping_add(0xd3c);
    let mut page = first;
    for _ in 0..28 {
        construct_page_281f0(&mut ngi.heap, page);
        page = page.wrapping_add(0x4c);
    }
    page = first;
    for _ in 0..28 {
        ngi.heap.set_word(page, 0, 0x27b03);
        page = page.wrapping_add(0x4c);
    }
    let end = page;
    eprintln!("ngi32_coverage terrain_pages_init shade={this:08x} first={first:08x} end={end:08x}");
    construct_27bf6(dx7, &mut ngi.heap, this);
    selection::construct_27c59(dx7, &mut ngi.heap, this);
    ngi.heap.set_word(this, 0x10065108, 0x27d25);
    ngi.heap.set_word(this.wrapping_add(4), 0x100650e8, 0x27d2b);
    ngi.heap.set_word(this.wrapping_add(8), 0x100650d8, 0x27d32);
    // GetTickCount @0x27d39, Terrain srand 0x58845 @0x27d40.
    seed();
    load_shade_shader_27d48(ngi, dx7, this, temp2);
    ngi.heap.set_word(this.wrapping_add(0xc10), outer, 0x27d88);
    let renderer = match ngi.acquire_terrain_renderer(dx7, 0x27dac) {
        Ok(renderer) => renderer,
        Err(error) => {
            // No renderer has been accepted yet, so +0xc9c is uninitialized.
            let (ngi, dx7) = parts(ctx);
            selection::destroy_284c0(dx7, &mut ngi.heap, this);
            destroy_284f9(dx7, &mut ngi.heap, this);
            release_shade_28860(ctx, parts, this, |_, _| Ok(()))?;
            return Err(error);
        }
    };
    ngi.heap
        .set_word(this.wrapping_add(0xc9c), renderer, 0x27d95);
    let parameter = ngi.heap.word(this.wrapping_add(0xc9c), 0x27db1);
    let eax = modes::configure_27770(
        &mut ngi.heap,
        |heap| heap,
        this,
        parameter,
        |heap, r, id| blend_supported_7020(renderer_ref(heap, r), id),
        |heap, r, id| technique_available_8940(renderer_ref(heap, r), id),
        |_, args| match args[1] {
            0x6c17c => eprintln!(concat!(
                "Terrain.dll RVA 0x2a647: BLEND_DISABLE alpha blend mode is not supported! ",
                "in CShade::InitAlphaBlendModeTranslateTable(), TERRAIN.DLL"
            )),
            0x6bf10 => eprintln!(concat!(
                "Terrain.dll RVA 0x277a2: TEXTUREMODE_MODULATE not supported ",
                "in CShade::ConfigureTextureAndAlphaBlendModes, TERRAIN.DLL"
            )),
            _ => unreachable!(),
        },
    );
    let table: [u32; 5] = std::array::from_fn(|i| {
        ngi.heap
            .word(this.wrapping_add(0xbfc + 4 * i as u32), 0x27770)
    });
    let techniques: [u32; 7] = std::array::from_fn(|i| {
        ngi.heap
            .word(this.wrapping_add(0x1918 + 4 * i as u32), 0x27770)
    });
    let defaults: [u32; 9] = std::array::from_fn(|i| {
        ngi.heap
            .word(this.wrapping_add(0xbd8 + 4 * i as u32), 0x27770)
    });
    eprintln!("ngi32_coverage terrain_shade_modes shade={this:08x} renderer={renderer:08x} eax={eax:08x} table={table:08x?} techniques={techniques:08x?} defaults={defaults:08x?}");
    let queue = fparkan_world::registry::get_queue_5230(ngi.queue_count_7951d0, ngi.queue_7951f0);
    ngi.heap.set_word(this.wrapping_add(0xc98), queue, 0x27dd4);
    let world = ngi.terrain_get_world_166a0(dx7);
    ngi.heap.set_word(this.wrapping_add(0xca0), world, 0x27dea);
    ngi.heap.set_word(this.wrapping_add(0xbd4), 0, 0x27df0);
    if let Err(error) = load(ctx, this) {
        release_shade_28860(ctx, parts, this, |ctx, p| {
            destroy_shade_inner_28370(ctx, parts, p, false, |_| Ok(()))
        })?;
        return Err(error);
    }
    let (ngi, dx7) = parts(ctx);
    ngi.heap.set_byte(this.wrapping_add(0xca8), 1, 0x27e03);
    atlas::construct_2fe60(ngi, dx7, this);
    ngi.heap.set_word(this.wrapping_add(0x1914), 0, 0x27e18);
    if let Err(error) = ngi.acquire_primitive_renderers(dx7) {
        release_shade_28860(ctx, parts, this, |ctx, p| {
            if let Err(cleanup) = destroy_shade_28370(ctx, parts, p, release_material) {
                eprintln!("terrain_buffer_cleanup error={cleanup}");
            }
            Ok(())
        })?;
        return Err(error);
    }
    let (ngi, dx7) = parts(ctx);
    ngi.heap.set_byte(this.wrapping_add(0x1671), 0, 0x27eb5);
    ngi.heap.set_byte(this.wrapping_add(0x1670), 0, 0x27ebb);
    ngi.heap.set_word(this.wrapping_add(0x1724), 1, 0x27ec1);
    ngi.heap.set_word(this.wrapping_add(0x1728), 6, 0x27ecb);
    ngi.heap.set_byte(this.wrapping_add(0x172c), 0, 0x27ed5);
    ngi.construct_water_27f88(dx7, this);
    ngi.heap.set_word(this.wrapping_add(0xccc), 0, 0x281ce);
    Ok(this)
}

// Terrain.dll RVA 0x28370, CShade destructor (represented fields and calls).
pub(in crate::ffi) fn destroy_shade_28370<C>(
    ctx: &mut C,
    parts: fn(&mut C) -> (&mut Ngi, &mut Dx7),
    this: u32,
    release_material: impl FnOnce(&mut C) -> Result<(), String>,
) -> Result<(), String> {
    destroy_shade_inner_28370(ctx, parts, this, true, release_material)
}

fn destroy_shade_inner_28370<C>(
    ctx: &mut C,
    parts: fn(&mut C) -> (&mut Ngi, &mut Dx7),
    this: u32,
    atlas_live: bool,
    release_material: impl FnOnce(&mut C) -> Result<(), String>,
) -> Result<(), String> {
    let (ngi, dx7) = parts(ctx);
    ngi.heap.set_word(this, 0x10065108, 0x2838d);
    ngi.heap.set_word(this.wrapping_add(4), 0x100650e8, 0x28393);
    ngi.heap.set_word(this.wrapping_add(8), 0x100650d8, 0x2839a);
    ngi.destroy_water_283a1(dx7, this);
    for (i, rva) in [0x2840a, 0x2842e].into_iter().enumerate() {
        let owner = ngi.terrain_buffers.primitive_buffers[i];
        if owner != 0 {
            ngi.close_primitive_1eaa0(dx7, owner);
            delete_block(&mut ngi.heap, dx7, owner, rva);
            ngi.terrain_buffers.primitive_buffers[i] = 0;
        }
    }
    let renderer = ngi.heap.word(this.wrapping_add(0xc9c), 0x28440);
    if renderer != 0 {
        eprintln!(
            "ngi32_coverage terrain_layers_closed refs={}",
            ngi.heap.word(renderer.wrapping_add(4), 0x2844c)
        );
        let refs = ngi.release_terrain_renderer(dx7, renderer);
        eprintln!(
            "ngi32_coverage terrain_vb_close head=0x{:08x} renderer_refs={refs}",
            ngi.lists.vertex_buffers
        );
    }
    let result = release_material(ctx);
    let (ngi, dx7) = parts(ctx);
    if atlas_live {
        atlas::destroy_302f0(ngi, dx7, this);
    }
    selection::destroy_284c0(dx7, &mut ngi.heap, this);
    destroy_284f9(dx7, &mut ngi.heap, this);
    result
}

#[cfg(test)]
mod tests;
