use std::cell::RefCell;

use super::*;
use crate::ffi::dx7_tests::{
    construct_terrain_shade_for_test, prepare_shade_fixture, started_textures,
};
use crate::ffi::terrain_view::TerrainView;
use fparkan_x87::ngi32::sound::lifetime::add_ref_c910;

fn replay_names(input: &str) -> (usize, Option<usize>) {
    const OWNER: u32 = OWNER_ADDRESS - 0x6000;
    const COMPONENT: u32 = COMPONENT_ADDRESS - 0x6000;
    const NAME: u32 = 0x3b200000;
    const LIST: u32 = 0x3b201000;
    const LISTENER: u32 = 0x3b202000;

    let (mut dx7, mut ngi) = started_textures();
    ngi.terrain_view = TerrainView::new();
    let initial_reflection = ngi.terrain_view.reflection;
    assert_eq!(
        (
            initial_reflection.owner_address,
            initial_reflection.component_address
        ),
        (0, 0)
    );
    assert!(!initial_reflection.matrix_present);
    assert_eq!(ngi.terrain_view.reflection_71f80, 0);
    let window = dx7.window();
    assert!(ngi.open_sound_11900(&mut dx7, window));
    let sound = ngi.sound.singleton_3a580;
    assert_eq!(add_ref_c910(&mut ngi.heap, sound), 2);
    assert_eq!(ngi.heap.word(sound + 0x6c, 0xc8e3), 0);
    prepare_shade_fixture(&mut ngi, &mut dx7);
    let shade = construct_terrain_shade_for_test(&mut ngi, &mut dx7);
    let renderer = ngi.world_renderer;
    ngi.heap.set_word(renderer + 4, 45, 0x4edcd);
    let initial = ngi.heap.clone();

    let (mut tested, mut reported) = (0, None);
    for (index, line) in input.lines().filter(|line| !line.is_empty()).enumerate() {
        let mut fields = line.split_whitespace();
        let kind = fields.next().unwrap();
        assert!(reported.is_none());
        if kind == "OK" {
            reported = Some(fields.next().unwrap().parse().unwrap());
            assert!(fields.next().is_none());
            continue;
        }
        assert_eq!(kind, "N");
        let bytes = fields.next().unwrap();
        let mut words = fields.map(|word| u32::from_str_radix(word, 16).unwrap());
        let [miss, outer, last, kind, a2, a138, child_parent, listener_scene, inner, component, has_list, refs_open, refs_close, frees, free_order] =
            std::array::from_fn(|_| words.next().unwrap());
        assert!(words.next().is_none(), "name row {index}");
        let name = if bytes == "-" {
            0
        } else {
            assert_eq!(bytes.len() % 2, 0, "name row {index}");
            let bytes: Vec<u8> = (0..bytes.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&bytes[i..i + 2], 16).unwrap())
                .collect();
            let words = bytes
                .chunks(4)
                .map(|chunk| {
                    let mut word = [0; 4];
                    word[..chunk.len()].copy_from_slice(chunk);
                    u32::from_le_bytes(word)
                })
                .collect();
            assert!(ngi.heap.blocks.insert(NAME, words).is_none());
            NAME
        };
        let list = match miss {
            1 => 0,
            0x63 => LIST,
            _ => panic!("unexpected allocation case {miss:#x}"),
        };
        assert!(!ngi.heap.mapped(LIST) && !ngi.heap.mapped(LISTENER));
        let release_start = dx7.release_log.len();
        dx7.queue_news([list, LISTENER]);
        let address = ngi
            .construct_camera_4ec60(&mut dx7, 3, OWNER, [name, 0, outer, last])
            .unwrap();
        assert_eq!(address, OWNER, "name row {index}");
        assert_eq!(ngi.terrain_view.reflection_71f80, 0);
        let pair = ngi.terrain_view.reflection;
        assert_eq!(
            (pair.owner_address, pair.component_address),
            (OWNER, COMPONENT)
        );
        assert!(!pair.matrix_present);
        assert_eq!(pair.wrapper, [0; 3]);
        let owner = &pair.owner;
        assert_eq!(
            owner[..8],
            [0x100665b4, 0x10066558, a2, 0, u32::MAX, list, 0, 10]
        );
        assert_eq!(owner[0x134 / 4..=0x138 / 4], [0x10066550, a138]);
        assert_eq!(owner[0x1a0 / 4], kind, "name row {index} camera kind");
        assert_eq!(u32::from(owner[5] != 0), has_list);
        assert_eq!(ngi.heap.mapped(LIST), has_list != 0);
        assert_eq!(owner[0x184 / 4..=0x18c / 4], [renderer, shade, shade + 4]);
        assert_eq!(owner[0x190 / 4], ngi.components.last_795288 + 4);
        assert_eq!(ngi.heap.word(renderer, 0x4edeb), RENDERER_VTABLE);
        assert_eq!(ngi.heap.word(shade, 0x4ee01), 0x10065108);
        assert_eq!(ngi.heap.word(owner[0x190 / 4], 0), 0x1006527c);
        assert_eq!(owner[0x194 / 4], LISTENER);
        assert_eq!(ngi.heap.word(LISTENER, 0), LISTENER_VTABLE);
        assert_eq!(ngi.heap.word(LISTENER + 4, 0), 1);
        assert_eq!(ngi.heap.word(LISTENER + 0x10, 0), 0);
        assert_eq!(ngi.heap.word(LISTENER + 0x74, 0), 0);
        assert_eq!(pair.component[..3], [0x10066344, 0x10066334, 0x1006632c]);
        assert_eq!(
            [
                pair.component[3].wrapping_sub(OWNER),
                ngi.heap.word(LISTENER + 0xc, 0).wrapping_sub(OWNER),
                owner[0x198 / 4].wrapping_sub(COMPONENT),
                owner[0x19c / 4].wrapping_sub(COMPONENT)
            ],
            [child_parent, listener_scene, inner, component],
            "name row {index} interfaces"
        );
        assert_eq!(ngi.heap.word(renderer + 4, 0), refs_open);
        assert_eq!(ngi.heap.word(sound + 0x50, 0), 2);
        assert_eq!(ngi.heap.word(sound + 0x6c, 0), LISTENER);
        assert_eq!(dx7.release_log.len(), release_start);

        let pair = RefCell::new(pair);
        let mut closed_refs = 0;
        let mut freed_owner = 0;
        let result = camera::delete_4ee80(
            OWNER + 4,
            1,
            |scene| closed_refs = ngi.destroy_camera_4eeb0(&mut dx7, &mut pair.borrow_mut(), scene),
            |base| {
                let mut pair = pair.borrow_mut();
                assert_eq!(pair.component_address, 0);
                assert_eq!(pair.owner_address, base);
                assert_eq!(pair.owner[1], 0x10066834);
                freed_owner = base;
                pair.owner_address = 0;
            },
        );
        ngi.terrain_view.reflection = pair.into_inner();
        assert_eq!(
            (result, freed_owner, closed_refs),
            (OWNER, OWNER, refs_close)
        );
        assert_eq!(ngi.heap.word(renderer + 4, 0), refs_close);
        assert_eq!(ngi.heap.word(sound + 0x50, 0), 2);
        assert_eq!(ngi.heap.word(sound + 0x6c, 0), 0);
        let closed = ngi.terrain_view.reflection;
        assert_eq!((closed.owner_address, closed.component_address), (0, 0));
        assert_eq!(closed.wrapper, [0; 3]);
        assert_eq!(ngi.terrain_view.reflection_71f80, 0);
        let expected_releases = [[2, LISTENER, 0, 0], [2, LIST, 0, 0]];
        let count = match (frees, free_order) {
            (3, 0x320) => 1,
            (4, 0x3210) => 2,
            _ => panic!("unknown native delete sequence {free_order:x} for {frees} blocks"),
        };
        assert_eq!(
            &dx7.release_log[release_start..],
            &expected_releases[..count]
        );
        if name != 0 {
            assert!(ngi.heap.blocks.remove(&name).is_some());
        }
        assert_eq!(ngi.heap, initial, "name row {index} heap after delete");
        tested += 1;
    }
    (tested, reported)
}

#[test]
fn reflection_name_matches_original() {
    assert_eq!(replay_names(NAME_VECTORS), (42, None));
}

#[test]
#[ignore = "requires the native s7m23-name.log table"]
fn reflection_name_matches_original_full() {
    let path = std::env::var_os("FPARKAN_S7M23_NAME").expect("set FPARKAN_S7M23_NAME");
    assert_eq!(
        replay_names(&std::fs::read_to_string(path).unwrap()),
        (756, Some(756))
    );
}

#[test]
fn reflection_name_reads_only_the_bytes_reached_by_each_comparison() {
    const ADDRESS: u32 = 0x3b200000;
    let kind = camera::reflection_kind_4ecd9(0, |address, rva| {
        panic!("NULL read {address:#x} at {rva:#x}")
    });
    assert_eq!(kind, 0);
    for (initial, third, expected_kind, reads) in [
        (&b"z"[..], &b"z"[..], 0, [1, 1, 1]),
        (b"\0", b"\0", 0, [1, 1, 1]),
        (b"Rz", b"Rz", 0, [2, 2, 2]),
        (b"R\0", b"R\0", 0, [2, 2, 2]),
        (b"REFLECTION\0X", b"REFLECTION\0X", 1, [11, 0, 11]),
        (
            b"REFLECTION_SHIFTED\0X",
            b"REFLECTION_SHIFTED\0X",
            2,
            [11, 19, 19],
        ),
        (b"REFLECTION\0", b"REFLECTION_SHIFTED\0", 2, [11, 0, 19]),
        (b"REFLECTION_SHIFTED\0", b"Z", 1, [11, 19, 1]),
        (b"X", b"REFLECTION_SHIFTED\0", 0, [1, 1, 19]),
    ] {
        let mut actual = Vec::new();
        let kind = camera::reflection_kind_4ecd9(ADDRESS, |address, rva| {
            actual.push((address, rva));
            let bytes = if matches!(rva, 0x4ed4e | 0x4ed5a) {
                third
            } else {
                initial
            };
            bytes[(address - ADDRESS) as usize]
        });
        assert_eq!(kind, expected_kind, "initial {initial:?}, last {third:?}");
        let expected: Vec<_> = [[0x4ece0, 0x4ecec], [0x4ed14, 0x4ed20], [0x4ed4e, 0x4ed5a]]
            .into_iter()
            .zip(reads)
            .flat_map(|(rvas, count)| {
                (0..count).map(move |offset| (ADDRESS + offset, rvas[(offset & 1) as usize]))
            })
            .collect();
        assert_eq!(actual, expected, "initial {initial:?}, last {third:?}");
    }
}

// GOG Terrain.dll SHA-256 AF87D1B2E728A0BE73C52BE3B44CC196AB46DA7799F25A15D40F8C9B0B425EAD.
// Rows from s7m23-name.log for the 0x4ec60 constructor and 0x4ee80 destructor.
const NAME_VECTORS: &str = r#"N - 63 0 0 0 0 0 0 4 8 0 1 2e 2d 4 3210
N - 1 0 ffffffff 0 0 0 0 4 8 0 0 2e 2d 3 320
N - 63 deadc0de ffffffff 0 deadc0de deadc0de 0 4 8 0 1 2e 2d 4 3210
N - 1 deadc0de 0 0 deadc0de deadc0de 0 4 8 0 0 2e 2d 3 320
N 00 63 0 0 0 0 0 0 4 8 0 1 2e 2d 4 3210
N 7200 63 0 0 0 0 0 0 4 8 0 1 2e 2d 4 3210
N 5200 63 0 0 0 0 0 0 4 8 0 1 2e 2d 4 3210
N ff00 63 0 0 0 0 0 0 4 8 0 1 2e 2d 4 3210
N 52fe00 63 0 0 0 0 0 0 4 8 0 1 2e 2d 4 3210
N 5245464c454354494f4e00 63 0 0 1 0 0 0 4 8 0 1 2e 2d 4 3210
N 5245464c454354494f4e00 1 0 ffffffff 1 0 0 0 4 8 0 0 2e 2d 3 320
N 5245464c454354494f4e00 1 deadc0de 0 1 deadc0de deadc0de 0 4 8 0 0 2e 2d 3 320
N 5245464c454354494f4e004100 63 0 0 1 0 0 0 4 8 0 1 2e 2d 4 3210
N 0045464c454354494f4e0000 1 0 ffffffff 0 0 0 0 4 8 0 0 2e 2d 3 320
N ff45464c454354494f4e0000 1 deadc0de 0 0 deadc0de deadc0de 0 4 8 0 0 2e 2d 3 320
N 5201464c454354494f4e0000 63 deadc0de ffffffff 0 deadc0de deadc0de 0 4 8 0 1 2e 2d 4 3210
N 5245464c454300494f4e0000 1 deadc0de 0 0 deadc0de deadc0de 0 4 8 0 0 2e 2d 3 320
N 5245464c45435449004e0000 63 deadc0de ffffffff 0 deadc0de deadc0de 0 4 8 0 1 2e 2d 4 3210
N 5245464c45435449ff4e0000 1 deadc0de 0 0 deadc0de deadc0de 0 4 8 0 0 2e 2d 3 320
N 5245464c454354494f200000 63 0 0 0 0 0 0 4 8 0 1 2e 2d 4 3210
N 5245464c454354494fff0000 1 deadc0de 0 0 deadc0de deadc0de 0 4 8 0 0 2e 2d 3 320
N 5245464c454354494f4e0100 1 0 ffffffff 0 0 0 0 4 8 0 0 2e 2d 3 320
N 5245464c456354494f4e00 63 deadc0de ffffffff 0 deadc0de deadc0de 0 4 8 0 1 2e 2d 4 3210
N 5245464c454354494f6e00 1 deadc0de 0 0 deadc0de deadc0de 0 4 8 0 0 2e 2d 3 320
N 5245464c454354494f4e5f5348494654454400 63 0 0 2 0 0 0 4 8 0 1 2e 2d 4 3210
N 5245464c454354494f4e5f5348494654454400 1 0 ffffffff 2 0 0 0 4 8 0 0 2e 2d 3 320
N 5245464c454354494f4e5f5348494654454400 63 deadc0de ffffffff 2 deadc0de deadc0de 0 4 8 0 1 2e 2d 4 3210
N 5245464c454354494f4e5f5348494654454400 1 deadc0de 0 2 deadc0de deadc0de 0 4 8 0 0 2e 2d 3 320
N 5245464c454354494f4e5f53484946544544004100 1 0 ffffffff 2 0 0 0 4 8 0 0 2e 2d 3 320
N ff45464c454354494f4e5f534849465445440000 1 0 ffffffff 0 0 0 0 4 8 0 0 2e 2d 3 320
N 5245464c014354494f4e5f534849465445440000 63 0 0 0 0 0 0 4 8 0 1 2e 2d 4 3210
N 5245464c45435449804e5f534849465445440000 1 0 ffffffff 0 0 0 0 4 8 0 0 2e 2d 3 320
N 5245464c454354494f4e00534849465445440000 63 0 0 1 0 0 0 4 8 0 1 2e 2d 4 3210
N 5245464c454354494f4e5f004849465445440000 1 deadc0de 0 0 deadc0de deadc0de 0 4 8 0 0 2e 2d 3 320
N 5245464c454354494f4e5f534849ff5445440000 1 0 ffffffff 0 0 0 0 4 8 0 0 2e 2d 3 320
N 5245464c454354494f4e5f5348494654ff440000 63 deadc0de ffffffff 0 deadc0de deadc0de 0 4 8 0 1 2e 2d 4 3210
N 5245464c454354494f4e5f534849465445ff0000 63 deadc0de ffffffff 0 deadc0de deadc0de 0 4 8 0 1 2e 2d 4 3210
N 5245464c454354494f4e5f534849465445440000 1 0 ffffffff 2 0 0 0 4 8 0 0 2e 2d 3 320
N 5245464c454354494f4e5f534849465445442000 1 deadc0de 0 0 deadc0de deadc0de 0 4 8 0 0 2e 2d 3 320
N 5245464c454354494f4e5f7348494654454400 63 0 0 0 0 0 0 4 8 0 1 2e 2d 4 3210
N 5245464c454354494f4e5f5348494654456400 63 0 0 0 0 0 0 4 8 0 1 2e 2d 4 3210
N 5245464c454354494f4e5f5348494654456400 1 deadc0de 0 0 deadc0de deadc0de 0 4 8 0 0 2e 2d 3 320
"#;
