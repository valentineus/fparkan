use super::*;
use crate::ffi::dx7_tests::{construct_terrain_shade_for_test, started_textures};
use fparkan_terrain::shade_lights::HEADERS;

const LAND: u32 = 0x3800_0000;
const SCENE: u32 = LAND + 4;

fn landscape(ngi: &mut Ngi) {
    ngi.heap.blocks.insert(LAND, vec![0xa5a5_a5a5; 0x7d40 / 4]);
    ngi.heap.set_word(LAND, 0x1006_44d0, 0);
    ngi.heap.set_word(SCENE, 0x1006_4474, 0);
    ngi.heap.set_word(LAND + 0x274, 0, 0);
}

#[test]
fn trace_does_not_read_fields_of_a_null_manager() {
    let mut heap = Heap::default();
    heap.blocks.insert(0x10, vec![0x1234]);
    assert!(heap.mapped(0x10));
    assert_eq!(trace_light_word(&heap, 0, 0x10, 0xed9b), None);
    assert_eq!(trace_word(None), "unmapped");
}

#[test]
fn landscape_light_uses_the_current_shade_and_scene_interfaces() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let shade = construct_terrain_shade_for_test(&mut ngi, &mut dx7);
    landscape(&mut ngi);
    assert_eq!(ngi.terrain_buffers.light.mask_733f8, 0xfff);
    create_ed96(&mut ngi, &mut dx7, LAND, SCENE);
    let manager = ngi.heap.word(LAND + 0x7bfc, 0);
    let rows = ngi.heap.word(manager + 0xc, 0);
    assert_eq!(shade_snapshot(&ngi.heap, 0, manager), None);
    assert_eq!(
        shade_snapshot(&ngi.heap, shade, manager),
        Some(([0; 3], false))
    );
    assert_eq!(ngi.heap.word(manager + 4, 0), SCENE);
    assert_eq!(ngi.heap.word(manager + 8, 0), SCENE);
    assert_eq!(ngi.heap.word(manager + 0x10, 0), 0);
    assert_eq!(ngi.heap.word(manager + 0x14, 0), 20);
    for row in 0..20 {
        assert_eq!(ngi.heap.word(rows + row * 0x5c, 0), 0x50);
        assert_eq!(ngi.heap.word(rows + row * 0x5c + 0x58, 0), 0xfff);
    }
    assert_eq!(notify_13d65(&mut ngi, &mut dx7, SCENE, 123), Ok(123));
    assert_eq!(
        shade_snapshot(&ngi.heap, shade, manager),
        Some(([0; 3], false))
    );
    for header in HEADERS {
        assert_eq!(ngi.heap.word(shade + header + 4, 0), 0);
    }
    assert_eq!(notify_13d65(&mut ngi, &mut dx7, SCENE, 0), Ok(1));
    assert_eq!(
        shade_snapshot(&ngi.heap, shade, manager),
        Some(([1; 3], true))
    );
    for (header, interface) in HEADERS.into_iter().zip([manager, LAND + 0x138, SCENE]) {
        let data = ngi.heap.word(shade + header, 0);
        assert_eq!(ngi.heap.word(shade + header + 4, 0), 1);
        assert_eq!(ngi.heap.word(data, 0), interface);
    }
    let releases = dx7.release_log.len();
    assert_eq!(release_100c9(&mut ngi, &mut dx7, SCENE), Ok(0));
    assert_eq!(
        dx7.release_log[releases..],
        [[2, rows, 0, 0], [2, manager, 0, 0]]
    );
    assert!(!ngi.heap.mapped(rows));
    assert!(!ngi.heap.mapped(manager));
    assert_eq!(
        shade_snapshot(&ngi.heap, shade, manager),
        Some(([0; 3], false))
    );
    for header in HEADERS {
        assert_eq!(ngi.heap.word(shade + header + 4, 0), 0);
    }
}

#[test]
fn failed_factory_result_is_published_before_later_dispatch() {
    let (mut dx7, mut ngi) = started_textures();
    landscape(&mut ngi);
    dx7.queue_news([0]);
    create_ed96(&mut ngi, &mut dx7, LAND, SCENE);
    assert_eq!(ngi.heap.word(LAND + 0x7bfc, 0), 0);
    assert_eq!(
        notify_13d65(&mut ngi, &mut dx7, SCENE, 0),
        Err(LightError::Read {
            rva: 0x13d63,
            address: 0
        })
    );
    assert_eq!(
        release_100c9(&mut ngi, &mut dx7, SCENE),
        Err(LightError::Read {
            rva: 0x100c7,
            address: 0
        })
    );
}
