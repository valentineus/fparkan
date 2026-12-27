use super::*;
use crate::ffi::dx7_tests::{construct_terrain_shade_for_test, started_textures};
use fparkan_terrain::{
    building_query::{query_33ab0, BUILDING_TABLE, SCENE_TABLE},
    landscape::frame_prepare::{prepare_16620, FrameHost, FramePrepared},
    shade_lights::{selection::SELECTED_HEADERS, HEADERS},
};
use fparkan_x87::ngi32::driver::Heap;

const LAND: u32 = 0x3800_0000;
const BUILDING: u32 = 0x3900_0000;
const LIST: u32 = 0x3a00_0000;
const ARGUMENT: u32 = 0x1357_2468;
const LAST: u32 = 0x8765_4321;

/// The building's +0x34260 slot is still open. This fixture observes its
/// arguments and return without installing a game dispatch.
struct Calls<'a> {
    heap: &'a mut Heap,
    prepasses: usize,
}

impl FrameHost for Calls<'_> {
    fn heap(&mut self) -> &mut Heap {
        self.heap
    }

    fn query(
        &mut self,
        receiver: u32,
        method: u32,
        iid: u32,
        out: &mut u32,
    ) -> Result<u32, LightError> {
        assert_eq!((receiver, iid), (BUILDING, 0x18));
        if method != 0x1003_3ab0 {
            return Err(LightError::MissingBinding {
                rva: 0x113a3,
                receiver: method,
                slot: 0,
            });
        }
        Ok(query_33ab0(
            self.heap,
            receiver,
            iid,
            out,
            |_, _, _, _, _| panic!("unexpected building query delegation"),
        ))
    }

    fn prepass(
        &mut self,
        receiver: u32,
        method: u32,
        argument: u32,
        flags: u32,
        last: u32,
    ) -> Result<u32, LightError> {
        assert_eq!(
            (receiver, argument, flags, last),
            (BUILDING + 0x10, ARGUMENT, 0, LAST)
        );
        if method != 0x1003_4260 {
            return Err(LightError::MissingBinding {
                rva: 0x113ba,
                receiver: method,
                slot: 0x2c,
            });
        }
        self.prepasses += 1;
        Ok(0xdead_beef)
    }
}

#[test]
fn prepared_frame_reaches_real_cshade_selection_once() {
    let (mut dx7, mut ngi) = started_textures();
    let shade = construct_terrain_shade_for_test(&mut ngi, &mut dx7);
    ngi.heap.blocks.insert(LAND, vec![0xa5a5_a5a5; 0x7d40 / 4]);
    ngi.heap.blocks.insert(BUILDING, vec![0; 0x40 / 4]);
    // Fixture-only mappings of the two original virtual tables.
    ngi.heap.blocks.insert(BUILDING_TABLE, vec![0x1003_3ab0]);
    let mut selected_table = vec![0; 0x30 / 4];
    selected_table[0x2c / 4] = 0x1003_4260;
    ngi.heap.blocks.insert(0x1006_546c, selected_table);
    ngi.heap.blocks.insert(SCENE_TABLE, vec![0x1003_39f0]);
    ngi.heap.blocks.insert(LIST, vec![BUILDING]);
    for (address, value) in [
        (LAND + 0x138 + 0x7ae8, 0),
        (LAND + 0x138 + 0x7ae0, shade),
        (LAND + 0x138 + 0x7a3c, LIST),
        (LAND + 0x138 + 0x7a40, 1),
        (BUILDING, BUILDING_TABLE),
        (BUILDING + 8, SCENE_TABLE),
        (BUILDING + 0x10, 0x1006_546c),
    ] {
        ngi.heap.set_word(address, value, 0);
    }
    let mut scratch = 0xfeed_beef;
    {
        let mut calls = Calls {
            heap: &mut ngi.heap,
            prepasses: 0,
        };
        assert_eq!(
            prepare_16620(&mut calls, LAND + 0x13c, ARGUMENT, 0, LAST, &mut scratch),
            Ok(FramePrepared::Select {
                flag_40: 0,
                clear_9: 1
            })
        );
        assert_eq!(calls.prepasses, 1);
    }
    assert_eq!(scratch, BUILDING + 0x10);
    assert_eq!(ngi.heap.word(LAND + 0x7c88, 0), 0);
    assert_eq!(
        select_113e1(&mut ngi, &mut dx7, LAND + 0x138, ARGUMENT),
        Ok(0)
    );
    for (i, (selected, _registered)) in SELECTED_HEADERS.into_iter().zip(HEADERS).enumerate() {
        assert_eq!(
            ngi.heap.word(LAND + 0x7c3c + i as u32 * 4, 0),
            ngi.heap.word(shade + selected, 0)
        );
    }
    let before = ngi.heap.clone();
    let mut calls = Calls {
        heap: &mut ngi.heap,
        prepasses: 0,
    };
    assert_eq!(
        prepare_16620(&mut calls, LAND + 0x13c, ARGUMENT, 0, LAST, &mut scratch),
        Ok(FramePrepared::AlreadyActive(1))
    );
    assert_eq!(calls.prepasses, 0);
    assert_eq!(*calls.heap, before);

    for (slot, site) in [(BUILDING_TABLE, 0x113a3), (0x1006_5498, 0x113ba)] {
        calls.heap.set_word(LAND + 0x138 + 0x7ae8, 0, 0);
        calls.heap.set_word(LAND + 0x7c88, 0x1111_2222, 0);
        calls.heap.set_word(slot, 0xbad0_cafe, 0);
        let mut expected = calls.heap.clone();
        expected.set_word(LAND + 0x138 + 0x7ae8, 1, 0);
        assert_eq!(
            prepare_16620(&mut calls, LAND + 0x13c, ARGUMENT, 0, LAST, &mut scratch),
            Err(LightError::MissingBinding {
                rva: site,
                receiver: 0xbad0_cafe,
                slot: if site == 0x113a3 { 0 } else { 0x2c },
            })
        );
        assert_eq!(*calls.heap, expected);
        calls.heap.set_word(
            slot,
            if site == 0x113a3 {
                0x1003_3ab0
            } else {
                0x1003_4260
            },
            0,
        );
    }
}
