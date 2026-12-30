use super::{Dx7, Ngi};
use fparkan_x87::ngi32::driver::{delete_block, new_block};
use fparkan_x87::ngi32::resource::ResourceCom;
use fparkan_x87::ngi32::rows::{self, Surface};
use fparkan_x87::ngi32::texture_object::{
    create_lockable_7e50, release_heap, LOCKABLE_VTABLE, TEXTURE_VTABLE,
};
use fparkan_x87::terrain::waves::select_page;

// Terrain.dll RVA 0x2fe60. The temporary Page contains 28 signed
// (x, width, y, height) records. It is consumed by Ngi32 0x7e50.
fn page_words() -> Vec<u32> {
    let mut page = Vec::with_capacity(58);
    page.extend([0x6567_6150, 28]);
    for (x, y, side) in [
        (0u16, 0u16, 128u16),
        (0, 128, 128),
        (128, 0, 128),
        (128, 128, 64),
        (128, 192, 64),
        (192, 192, 64),
        (192, 128, 64),
    ] {
        let half = side / 2;
        for (dx, dy) in [(0, 0), (half, 0), (half, half), (0, half)] {
            // Original visits the lower-left quadrant before the upper-right.
            let (dx, dy) = (dy, dx);
            page.push(u32::from(x + dx) | (u32::from(half) << 16));
            page.push(u32::from(y + dy) | (u32::from(half) << 16));
        }
    }
    page
}

// Terrain.dll RVA 0x320a0, Ngi32 lockable texture slot +0x20 (0x107b0).
fn lock_320a0(ngi: &mut Ngi, dx7: &mut Dx7, wrapper: u32) {
    let tex = ngi.heap.word(wrapper.wrapping_add(4), 0x320a3);
    let mut surface: Surface = ngi.heap.blocks[&tex]
        .as_slice()
        .try_into()
        .expect("lockable texture");
    assert_eq!(surface[0], LOCKABLE_VTABLE, "Terrain.dll RVA 0x320a9");
    let base = surface[9];
    let records = ngi.heap.blocks[&base].as_chunks::<8>().0.to_vec();
    assert_eq!(surface[33] & 255, 0, "Ngi32.dll RVA 0x107b0: pending spans");
    let result = rows::lock(
        &mut surface,
        tex,
        &mut [],
        &mut [],
        &mut ngi.terrain_view.stack,
        &records,
        base,
        &mut ngi.globals.hresult,
        |surface, rect, desc, flags, event| {
            dx7.surface_lock(&mut ngi.heap, surface, rect, desc, flags, event)
        },
    );
    ngi.heap
        .blocks
        .get_mut(&tex)
        .unwrap()
        .copy_from_slice(&surface);
    ngi.heap.set_word(wrapper.wrapping_add(8), result, 0x320ac);
}

// Terrain.dll RVA 0x2bf40, Ngi32 lockable texture slot +0x0c (0x10b30).
fn unlock_2bf40(ngi: &mut Ngi, dx7: &mut Dx7, wrapper: u32) {
    let tex = ngi.heap.word(wrapper.wrapping_add(4), 0x2bf40);
    let mut surface: Surface = ngi.heap.blocks[&tex]
        .as_slice()
        .try_into()
        .expect("lockable texture");
    assert_eq!(surface[0], LOCKABLE_VTABLE, "Terrain.dll RVA 0x2bf46");
    assert_eq!(surface[33] & 255, 0, "Ngi32.dll RVA 0x10b30: pending spans");
    rows::unlock(
        &mut surface,
        &mut [],
        &mut [],
        &mut ngi.terrain_view.stack,
        &mut ngi.globals.hresult,
        |surface, rect, _| dx7.surface_unlock(&mut ngi.heap, surface, rect),
    );
    ngi.heap
        .blocks
        .get_mut(&tex)
        .unwrap()
        .copy_from_slice(&surface);
}

// The constructor locks, clears, then unlocks the selected atlas page.
fn clear_atlas(ngi: &mut Ngi, dx7: &mut Dx7, wrapper: u32, tex: u32) {
    lock_320a0(ngi, dx7, wrapper);
    let surface: Surface = ngi.heap.blocks[&tex]
        .as_slice()
        .try_into()
        .expect("lockable texture");
    if surface[27] != 0 && surface[13] != 0 {
        let pixels = ngi.heap.bytes_mut(surface[27], 0x10a40);
        rows::clear(&surface, tex, pixels, 0, &mut ngi.terrain_view.stack);
    }
    unlock_2bf40(ngi, dx7, wrapper);
}

// Terrain.dll RVA 0x2fe60, including the factory and initial clear.
pub(super) fn construct_2fe60(ngi: &mut Ngi, dx7: &mut Dx7, this: u32) {
    super::init_atlas_2fe60(&mut ngi.heap, this);
    let wrapper = new_block(&mut ngi.heap, dx7, 0x10, 0x301bf);
    if wrapper != 0 {
        // The Page lives on the original stack only for the factory call.
        const PAGE: u32 = 0x5ffd_0000;
        let page = page_words();
        assert!((0..page.len() as u32 * 4).all(|i| !ngi.heap.mapped(PAGE + i)));
        ngi.heap.blocks.insert(PAGE, page);
        ngi.heap.set_word(wrapper.wrapping_add(0xc), 0x100, 0x301e6);
        ngi.heap.set_word(wrapper, 0x1006_5408, 0x301ed);
        let renderer = ngi.heap.word(this.wrapping_add(0xc9c), 0x301db);
        assert_eq!(
            ngi.heap.word(renderer, 0x301f3),
            fparkan_x87::ngi32::create::RENDERER_VTABLE
        );
        let tex = create_lockable_7e50(
            &mut ngi.lists,
            &mut ngi.globals,
            &ngi.data,
            &mut ngi.heap,
            dx7,
            &mut ngi.terrain_view.stack,
            renderer,
            0x2000_0100,
            PAGE,
            0,
        );
        ngi.heap.blocks.remove(&PAGE);
        ngi.heap.set_word(wrapper.wrapping_add(4), tex, 0x30201);
        if tex == 0 {
            panic!("Terrain.dll RVA 0x30215: 0x4fe60 diagnostic is not bound (ecx=0x1006a3fc, edx=0x1006bf7c, argument=0x1006bf60)");
        }
    }
    ngi.heap
        .set_word(this.wrapping_add(0xd28), wrapper, 0x3021e);
    // Neither allocation failure nor a null factory result is checked here.
    // The original dereferences the stored wrapper and texture unconditionally.
    let tex = ngi.heap.word(wrapper.wrapping_add(4), 0x30224);
    assert_eq!(
        ngi.heap.word(tex, 0x3022a),
        LOCKABLE_VTABLE,
        "Terrain.dll RVA 0x30237"
    );
    select_page(&mut ngi.heap, &mut ngi.terrain_view.stack, tex, u32::MAX);
    clear_atlas(ngi, dx7, wrapper, tex);

    ngi.heap.set_byte(this.wrapping_add(0x1594), 1, 0x30265);
    for (offset, rva) in [(0x15b4, 0x3026c), (0x15b0, 0x30272), (0x15ac, 0x30278)] {
        ngi.heap
            .set_word(this.wrapping_add(offset), 0x3f80_0000, rva);
    }
    ngi.heap.set_word(this.wrapping_add(0x1598), 0x50, 0x30284);
    for (offset, rva) in [
        (0x15a4, 0x3028e),
        (0x15a0, 0x30294),
        (0x159c, 0x3029a),
        (0x15c4, 0x302a0),
        (0x15c0, 0x302a6),
        (0x15bc, 0x302ac),
        (0x15d4, 0x302b2),
        (0x15d0, 0x302b8),
        (0x15cc, 0x302be),
        (0x15dc, 0x302c4),
    ] {
        ngi.heap.set_word(this.wrapping_add(offset), 0, rva);
    }
    let tex = ngi.heap.word(wrapper.wrapping_add(4), 0x302ca);
    ngi.heap.set_word(this.wrapping_add(0x15e0), tex, 0x302cd);
}

// Terrain.dll RVA 0x302f0, CShade's atlas destructor call.
pub(super) fn destroy_302f0(ngi: &mut Ngi, dx7: &mut Dx7, this: u32) {
    let wrapper = ngi.heap.word(this.wrapping_add(0xd28), 0x302f0);
    if wrapper != 0 {
        assert_eq!(
            ngi.heap.word(wrapper, 0x302fa),
            0x1006_5408,
            "Terrain.dll RVA 0x302fe: unknown atlas wrapper vtable"
        );
        destroy_320c0(ngi, dx7, wrapper, 1);
    }
}

// Terrain.dll RVA 0x320c0, scalar deleting destructor. The virtual Release
// is unconditional, and the low flag bit controls only deletion of this.
fn destroy_320c0(ngi: &mut Ngi, dx7: &mut Dx7, wrapper: u32, flags: u32) -> u32 {
    let texture = ngi.heap.word(wrapper.wrapping_add(4), 0x320c3);
    ngi.heap.set_word(wrapper, 0x1006_5408, 0x320c6);
    let vtable = ngi.heap.word(texture, 0x320cc);
    assert!(
        matches!(vtable, LOCKABLE_VTABLE | TEXTURE_VTABLE),
        "Terrain.dll RVA 0x320ce: unsupported texture vtable {vtable:#x}"
    );
    release_heap(&mut ngi.lists, &mut ngi.heap, dx7, texture);
    if flags & 1 != 0 {
        delete_block(&mut ngi.heap, dx7, wrapper, 0x320d9);
    }
    wrapper
}

// Use the same DirectDraw surface and CRT allocator as the CShade constructor.
impl fparkan_fx::shadow::ShadowCom for crate::ffi::VulkanSmokeRenderer {
    fn shadow_lock(
        &mut self,
        heap: &mut fparkan_x87::ngi32::driver::Heap,
        surface: u32,
        rect: u32,
        desc: &mut [u32; 31],
        flags: u32,
        event: u32,
    ) -> u32 {
        fparkan_x87::ngi32::resource::ResourceCom::surface_lock(
            &mut self.ngi_com.dx7,
            heap,
            surface,
            rect,
            desc,
            flags,
            event,
        )
    }
    fn shadow_unlock(
        &mut self,
        heap: &mut fparkan_x87::ngi32::driver::Heap,
        surface: u32,
        rect: u32,
    ) -> u32 {
        fparkan_x87::ngi32::resource::ResourceCom::surface_unlock(
            &mut self.ngi_com.dx7,
            heap,
            surface,
            rect,
        )
    }
    fn shadow_abandon_lock(&mut self, heap: &mut fparkan_x87::ngi32::driver::Heap, surface: u32) {
        self.ngi_com.dx7.abandon_texture_lock(heap, surface);
    }
    fn shadow_alloc(
        &mut self,
        heap: &mut fparkan_x87::ngi32::driver::Heap,
        bytes: u32,
        rva: u32,
    ) -> u32 {
        new_block(heap, &mut self.ngi_com.dx7, bytes, rva)
    }
    fn shadow_free(&mut self, heap: &mut fparkan_x87::ngi32::driver::Heap, block: u32, rva: u32) {
        delete_block(heap, &mut self.ngi_com.dx7, block, rva)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi::dx7_tests::started_textures;

    const SHADE: u32 = 0x3000_0000;

    #[test]
    fn page_matches_original_stack_descriptor() {
        let page = page_words();
        assert_eq!(&page[..2], &[0x6567_6150, 28]);
        let records: Vec<_> = page[2..]
            .chunks_exact(2)
            .map(|p| {
                (
                    p[0] as u16,
                    (p[0] >> 16) as u16,
                    p[1] as u16,
                    (p[1] >> 16) as u16,
                )
            })
            .collect();
        assert_eq!(
            records,
            [
                (0, 64, 0, 64),
                (0, 64, 64, 64),
                (64, 64, 64, 64),
                (64, 64, 0, 64),
                (0, 64, 128, 64),
                (0, 64, 192, 64),
                (64, 64, 192, 64),
                (64, 64, 128, 64),
                (128, 64, 0, 64),
                (128, 64, 64, 64),
                (192, 64, 64, 64),
                (192, 64, 0, 64),
                (128, 32, 128, 32),
                (128, 32, 160, 32),
                (160, 32, 160, 32),
                (160, 32, 128, 32),
                (128, 32, 192, 32),
                (128, 32, 224, 32),
                (160, 32, 224, 32),
                (160, 32, 192, 32),
                (192, 32, 192, 32),
                (192, 32, 224, 32),
                (224, 32, 224, 32),
                (224, 32, 192, 32),
                (192, 32, 128, 32),
                (192, 32, 160, 32),
                (224, 32, 160, 32),
                (224, 32, 128, 32),
            ]
        );
    }

    #[test]
    fn atlas_factory_clears_and_releases_its_texture() {
        let (mut dx7, mut ngi) = started_textures();
        let before = ngi.heap.blocks.clone();
        let live = dx7.live_objects();
        let lists = ngi.lists.clone();
        ngi.heap.blocks.insert(SHADE, vec![0xbaad_f00d; 0x1950 / 4]);
        ngi.heap.set_word(SHADE + 0xc9c, ngi.world_renderer, 0);
        construct_2fe60(&mut ngi, &mut dx7, SHADE);
        let wrapper = ngi.heap.word(SHADE + 0xd28, 0);
        let tex = ngi.heap.word(wrapper + 4, 0);
        let surface = ngi.heap.word(tex + 0x34, 0);
        assert_eq!(ngi.heap.word(wrapper, 0), 0x1006_5408);
        assert_eq!(ngi.heap.word(wrapper + 0xc, 0), 256);
        assert_eq!(ngi.heap.word(SHADE + 0x15e0, 0), tex);
        assert_eq!(ngi.heap.word(tex + 0x28, 0), 28);
        assert_eq!(ngi.heap.word(tex + 0x30, 0), u32::MAX);
        assert_eq!(ngi.heap.word(tex + 0x6c, 0), 0);
        assert_eq!(ngi.heap.byte(SHADE + 0x1594, 0), 1);
        assert_eq!(ngi.heap.word(SHADE + 0x1598, 0), 0x50);
        for offset in [0x15ac, 0x15b0, 0x15b4] {
            assert_eq!(ngi.heap.word(SHADE + offset, 0), 0x3f80_0000);
        }
        let (_, _, pixels, unlocks) = dx7.texture_level(surface).expect("unlocked atlas");
        assert_eq!(unlocks, 1);
        assert!(pixels.iter().all(|&word| word == 0));
        // Seed the same locked surface with nonzero data before exercising the
        // constructor's clear path again. Fresh surfaces start at zero.
        lock_320a0(&mut ngi, &mut dx7, wrapper);
        let pixels_address = ngi.heap.word(tex + 0x6c, 0);
        let pixels = ngi.heap.bytes_mut(pixels_address, 0x10a40);
        pixels.fill(0xa5);
        unlock_2bf40(&mut ngi, &mut dx7, wrapper);
        assert!(dx7
            .texture_words(surface)
            .unwrap()
            .iter()
            .all(|&w| w == 0xa5a5a5a5));
        clear_atlas(&mut ngi, &mut dx7, wrapper, tex);
        let (_, _, pixels, unlocks) = dx7.texture_level(surface).expect("unlocked atlas");
        assert_eq!(unlocks, 3);
        assert!(pixels.iter().all(|&word| word == 0));
        destroy_302f0(&mut ngi, &mut dx7, SHADE);
        assert_eq!(ngi.lists, lists);
        assert_eq!(dx7.live_objects(), live);
        ngi.heap.blocks.remove(&SHADE);
        assert_eq!(ngi.heap.blocks, before);
    }

    #[test]
    fn atlas_constructor_publishes_the_rectangles_used_by_shadow_rendering() {
        let (mut dx7, mut ngi) = started_textures();
        ngi.heap.blocks.insert(SHADE, vec![0xbaad_f00d; 0x1950 / 4]);
        ngi.heap.set_word(SHADE + 0xc9c, ngi.world_renderer, 0);
        construct_2fe60(&mut ngi, &mut dx7, SHADE);
        let wrapper = ngi.heap.word(SHADE + 0xd28, 0);
        let texture = ngi.heap.word(wrapper + 4, 0);
        assert_eq!(ngi.heap.word(SHADE + 0x15e0, 0), texture);
        assert_eq!(ngi.heap.word(texture + 0x80, 0), 2);
        assert_eq!(ngi.heap.word(texture + 0x28, 0), 28);
        let descriptor = page_words();
        for (slot, record) in descriptor[2..].chunks_exact(2).enumerate() {
            let (x, width) = (record[0] as u16, (record[0] >> 16) as u16);
            let (y, height) = (record[1] as u16, (record[1] >> 16) as u16);
            assert_eq!(width, height);
            assert_eq!(
                fparkan_fx::shadow::shadow_texture_page(&ngi.heap, texture, slot).unwrap(),
                ([usize::from(x), usize::from(y)], usize::from(width)),
                "slot {slot}"
            );
        }
        assert_eq!(
            fparkan_fx::shadow::shadow_texture_page(&ngi.heap, texture, 12).unwrap(),
            ([128, 128], 32)
        );
        destroy_302f0(&mut ngi, &mut dx7, SHADE);
    }

    #[test]
    fn interrupted_shadow_lock_returns_storage_without_an_unlock() {
        let (mut dx7, mut ngi) = started_textures();
        ngi.heap.blocks.insert(SHADE, vec![0xbaad_f00d; 0x1950 / 4]);
        ngi.heap.set_word(SHADE + 0xc9c, ngi.world_renderer, 0);
        construct_2fe60(&mut ngi, &mut dx7, SHADE);
        let wrapper = ngi.heap.word(SHADE + 0xd28, 0);
        let texture = ngi.heap.word(wrapper + 4, 0);
        let surface = ngi.heap.word(texture + 0x34, 0);
        let unlocks = dx7.texture_level(surface).unwrap().3;
        lock_320a0(&mut ngi, &mut dx7, wrapper);
        let address = ngi.heap.word(texture + 0x6c, 0);
        ngi.heap.set_word(address, 0x1234_5678, 0);
        dx7.abandon_texture_lock(&mut ngi.heap, surface);
        assert!(!ngi.heap.mapped(address));
        assert_eq!(ngi.heap.word(texture + 0x6c, 0), address);
        let (_, _, words, after) = dx7.texture_level(surface).unwrap();
        assert_eq!(after, unlocks);
        assert_eq!(words[0], 0x1234_5678);
        destroy_302f0(&mut ngi, &mut dx7, SHADE);
    }

    #[test]
    fn atlas_deleting_destructor_obeys_flags_and_returns_wrapper() {
        for flags in [0, 1, 2, 3, 0x100, 0x101] {
            let (mut dx7, mut ngi) = started_textures();
            let before = ngi.heap.blocks.clone();
            let live = dx7.live_objects();
            let lists = ngi.lists.clone();
            ngi.heap.blocks.insert(SHADE, vec![0xbaad_f00d; 0x1950 / 4]);
            ngi.heap.set_word(SHADE + 0xc9c, ngi.world_renderer, 0);
            construct_2fe60(&mut ngi, &mut dx7, SHADE);
            let wrapper = ngi.heap.word(SHADE + 0xd28, 0);
            let texture = ngi.heap.word(wrapper + 4, 0);
            let records = ngi.heap.word(texture + 0x24, 0);
            let surface = ngi.heap.word(texture + 0x34, 0);
            let points = ngi.heap.word(texture + 0x60, 0);
            let spans = ngi.heap.word(texture + 0x64, 0);
            // 0x320ac stores the lock return at wrapper+8. Unlock does not clear it.
            assert_eq!(ngi.heap.word(wrapper + 8, 0), texture.wrapping_add(0x6c));
            assert_eq!(points, 0);
            let calls = dx7.release_log.len();
            assert_eq!(destroy_320c0(&mut ngi, &mut dx7, wrapper, flags), wrapper);
            let mut expected = vec![
                [2, spans, 0, 0],
                [2, points, 0, 0],
                [7, surface, 0, 0],
                [2, records, 0, 0],
                [2, texture, 0, 0],
            ];
            if flags & 1 != 0 {
                expected.push([2, wrapper, 0, 0]);
                assert!(!ngi.heap.mapped(wrapper));
            } else {
                assert_eq!(
                    ngi.heap.blocks[&wrapper],
                    [0x1006_5408, texture, texture.wrapping_add(0x6c), 256]
                );
            }
            assert_eq!(dx7.release_log[calls..], expected);
            if flags & 1 == 0 {
                delete_block(&mut ngi.heap, &mut dx7, wrapper, 0x320d9);
            }
            assert_eq!(ngi.lists, lists);
            assert_eq!(dx7.live_objects(), live);
            ngi.heap.blocks.remove(&SHADE);
            assert_eq!(ngi.heap.blocks, before);
        }
    }

    #[test]
    fn atlas_deleting_destructor_dereferences_texture_before_optional_delete() {
        let (mut dx7, mut ngi) = started_textures();
        let wrapper = 0x3001_0000;
        ngi.heap
            .blocks
            .insert(wrapper, vec![0xbaad_f00d, 0, 0, 256]);
        let calls = dx7.release_log.len();
        let fault = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            destroy_320c0(&mut ngi, &mut dx7, wrapper, 1);
        }))
        .unwrap_err();
        let message = fault
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| fault.downcast_ref::<&str>().copied())
            .unwrap();
        assert!(message.contains("0x320cc"));
        assert_eq!(ngi.heap.blocks[&wrapper], [0x1006_5408, 0, 0, 256]);
        assert_eq!(dx7.release_log.len(), calls);
    }

    #[test]
    fn atlas_null_allocation_faults_and_factory_diagnostic_is_unbound() {
        for fail_factory in [false, true] {
            let (mut dx7, mut ngi) = started_textures();
            ngi.heap.blocks.insert(SHADE, vec![0xbaad_f00d; 0x1950 / 4]);
            ngi.heap.set_word(SHADE + 0xc9c, ngi.world_renderer, 0);
            if fail_factory {
                ngi.data.formats[4][6] = 0;
                dx7.queue_news([0x3001_0000]);
            } else {
                dx7.queue_news([0]);
            }
            let fault = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                construct_2fe60(&mut ngi, &mut dx7, SHADE);
            }))
            .unwrap_err();
            if fail_factory {
                let message = fault
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| fault.downcast_ref::<&str>().copied())
                    .unwrap();
                assert!(message.contains("0x30215") && message.contains("0x4fe60"));
                // The original calls the diagnostic before publishing +0xd28.
                assert_eq!(ngi.heap.word(SHADE + 0xd28, 0), 0xbaad_f00d);
            } else {
                // A null wrapper is published before the original faults.
                assert_eq!(ngi.heap.word(SHADE + 0xd28, 0), 0);
            }
            assert_eq!(ngi.heap.word(SHADE + 0x1594, 0), 0xbaad_f00d);
            if fail_factory {
                assert_eq!(ngi.heap.word(0x3001_0000 + 4, 0), 0);
                assert_eq!(ngi.heap.word(0x3001_0000 + 0xc, 0), 256);
            }
        }
    }
}
