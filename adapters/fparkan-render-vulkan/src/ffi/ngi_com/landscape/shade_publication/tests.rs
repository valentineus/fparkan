use std::panic::{catch_unwind, AssertUnwindSafe};

use super::publish_fdc6;
use crate::ffi::dx7_tests::started_textures;

const BASE: u32 = 0x3800_0000;

#[test]
fn cached_shade_is_published_verbatim_without_changing_renderer() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.heap.blocks.insert(BASE, vec![0xa5a5_a5a5; 0x7d40 / 4]);
    ngi.terrain_buffers.shade_flag_72048 = 1;

    for shade in [0x1234_5678, 0, 0xfedc_ba98] {
        ngi.terrain_buffers.shade_71f78 = shade;
        let mut expected = ngi.heap.clone();
        for (offset, value) in [
            (0x7c90, 0),
            (0x7c18, shade),
            (0x7c20, 0),
            (0x7c24, 0x10),
            (0x7c94, 2),
        ] {
            expected.set_word(BASE + offset, value, 0);
        }
        publish_fdc6(&mut ngi, &mut dx7, BASE);
        assert_eq!(ngi.heap, expected);
        assert_eq!(ngi.heap.word(BASE + 0x7c1c, 0), 0xa5a5_a5a5);
        assert_eq!(ngi.terrain_buffers.shade_flag_72048, 1);
        assert_eq!(ngi.terrain_buffers.shade_71f78, shade);
    }
}

#[test]
fn cold_owner_stops_after_the_preceding_store() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.heap.blocks.insert(BASE, vec![0xa5a5_a5a5; 0x7d40 / 4]);
    ngi.terrain_buffers.shade_flag_72048 = 0;
    ngi.terrain_buffers.shade_71f78 = 0x1234_5678;
    let mut expected = ngi.heap.clone();
    expected.set_word(BASE + 0x7c90, 0, 0xfdc0);

    let error = catch_unwind(AssertUnwindSafe(|| publish_fdc6(&mut ngi, &mut dx7, BASE)))
        .expect_err("cold construction requires the World3D owner");
    assert!(error.downcast_ref::<String>().unwrap().contains("0xfdc6"));
    assert_eq!(ngi.heap, expected);
    assert_eq!(ngi.terrain_buffers.shade_flag_72048, 0);
    assert_eq!(ngi.terrain_buffers.shade_71f78, 0x1234_5678);
}
