use super::super::{create_ed96, notify_13d65};
use super::*;
use crate::ffi::dx7_tests::{construct_terrain_shade_for_test, started_textures};
use fparkan_terrain::{
    light,
    shade_lights::{selection::SELECTED_HEADERS, HEADERS},
};
use fparkan_x87::ngi32::driver::Heap;

const LAND: u32 = 0x3800_0000;
const OTHER: u32 = 0x3810_0000;
const THIRD: u32 = 0x3820_0000;

fn landscape(ngi: &mut Ngi, base: u32, shade: u32) {
    ngi.heap.blocks.insert(base, vec![0xa5a5_a5a5; 0x7d40 / 4]);
    for (offset, value) in [
        (0, 0x1006_44d0),
        (4, 0x1006_4474),
        (0x274, 0),
        (0x138, 0x1006_4404),
        (0x13c, 0x1006_43d0),
        (0x7c18, shade),
    ] {
        ngi.heap.set_word(base + offset, value, 0);
    }
}

fn active_light(ngi: &mut Ngi, dx7: &mut Dx7, base: u32, nonlocal: bool) -> u32 {
    let scene = base + 4;
    create_ed96(ngi, dx7, base, scene);
    let manager = ngi.heap.word(base + 0x7bfc, 0);
    let id = light::allocate_4c600(
        &mut Bound { dx7 },
        &mut ngi.heap,
        &ngi.terrain_buffers.light,
        manager,
        3,
    )
    .unwrap();
    light::set_mode_4c1d0(&mut ngi.heap, manager, id, 1).unwrap();
    if nonlocal {
        light::set_flags_4c670(&mut Bound { dx7 }, &mut ngi.heap, manager, id, 0x8000_0000)
            .unwrap();
    }
    notify_13d65(ngi, dx7, scene, 0).unwrap();
    manager
}

fn selected(heap: &Heap, shade: u32, group: usize, count: u32) -> Vec<u32> {
    let header = shade + SELECTED_HEADERS[group];
    assert_eq!(heap.word(header + 4, 0), count);
    let data = heap.word(header, 0);
    (0..count).map(|i| heap.word(data + i * 4, 0)).collect()
}

#[test]
fn frame_selection_publishes_the_three_live_arrays_and_count() {
    let (mut dx7, mut ngi) = started_textures();
    let shade = construct_terrain_shade_for_test(&mut ngi, &mut dx7);
    landscape(&mut ngi, LAND, shade);
    landscape(&mut ngi, OTHER, shade);
    landscape(&mut ngi, THIRD, shade);
    let receiver = LAND + 0x138;
    assert_eq!(
        select_113e1(&mut ngi, &mut dx7, receiver, 0xdead_beef),
        Ok(0)
    );
    for (group, header) in SELECTED_HEADERS.into_iter().enumerate() {
        assert_eq!(
            ngi.heap.word(LAND + 0x7c3c + group as u32 * 4, 0),
            ngi.heap.word(shade + header, 0)
        );
    }
    assert_eq!(ngi.heap.word(LAND + 0x7c38, 0), 0);

    let local = active_light(&mut ngi, &mut dx7, OTHER, false);
    let nonlocal = active_light(&mut ngi, &mut dx7, LAND, true);
    active_light(&mut ngi, &mut dx7, THIRD, true);
    assert_eq!(select_113e1(&mut ngi, &mut dx7, receiver, 0), Ok(2));
    assert_eq!(selected(&ngi.heap, shade, 0, 2), [local, nonlocal]);
    assert_eq!(
        selected(&ngi.heap, shade, 1, 2),
        [OTHER + 0x138, LAND + 0x138]
    );
    assert_eq!(selected(&ngi.heap, shade, 2, 2), [OTHER + 4, LAND + 4]);
    assert_eq!(ngi.heap.word(LAND + 0x7c38, 0), 2);
    for (group, header) in SELECTED_HEADERS.into_iter().enumerate() {
        assert_eq!(
            ngi.heap.word(LAND + 0x7c3c + group as u32 * 4, 0),
            ngi.heap.word(shade + header, 0)
        );
    }
}

#[test]
fn failed_output_keeps_prior_stores_and_does_not_publish_eax() {
    let (mut dx7, mut ngi) = started_textures();
    let shade = construct_terrain_shade_for_test(&mut ngi, &mut dx7);
    ngi.heap.blocks.insert(LAND, vec![0xa5a5_a5a5; 0x7c44 / 4]);
    ngi.heap.set_word(LAND + 0x7c18, shade, 0);
    assert_eq!(
        select_113e1(&mut ngi, &mut dx7, LAND + 0x138, 0),
        Err(LightError::Write {
            rva: 0x2b072,
            address: LAND + 0x7c44,
        })
    );
    assert_eq!(ngi.heap.word(LAND + 0x7c38, 0), 0xa5a5_a5a5);
    for (group, header) in SELECTED_HEADERS.into_iter().take(2).enumerate() {
        assert_eq!(
            ngi.heap.word(LAND + 0x7c3c + group as u32 * 4, 0),
            ngi.heap.word(shade + header, 0)
        );
    }
}

#[test]
fn owner_138_masks_focus_to_zero_before_scanning() {
    let (mut dx7, mut ngi) = started_textures();
    let shade = construct_terrain_shade_for_test(&mut ngi, &mut dx7);
    landscape(&mut ngi, OTHER, shade);
    let nonlocal = active_light(&mut ngi, &mut dx7, OTHER, true);
    let iid18 = ngi.heap.word(shade + HEADERS[1], 0);
    // A failed IID18 query may leave a zero word in the registration array.
    ngi.heap.set_word(iid18, 0, 0);
    ngi.heap.blocks.insert(0x138, vec![0xa5a5_a5a5; 0x7b10 / 4]);
    ngi.heap.set_word(0x138 + 0x7ae0, shade, 0);
    assert_eq!(select_113e1(&mut ngi, &mut dx7, 0x138, 0), Ok(1));
    assert_eq!(selected(&ngi.heap, shade, 0, 1), [nonlocal]);
    assert_eq!(selected(&ngi.heap, shade, 1, 1), [0]);
    assert_eq!(selected(&ngi.heap, shade, 2, 1), [OTHER + 4]);
    assert_eq!(ngi.heap.word(0x138 + 0x7b00, 0), 1);
}
