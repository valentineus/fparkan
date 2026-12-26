use super::*;
use crate::ai::research::{bind_research_01fa0, bind_trf_10e00};
use crate::misload::set_trf_index_02a30;
use std::sync::Arc;

const MISLOAD: u32 = 0x1000_0000;
const AI: u32 = 0x2000_0000;
const STATE: u32 = 0x7100_0000;
const SUPER: [u32; 2] = [0x7101_0000, 0x7102_0000];

fn map_slot(heap: &mut Heap, address: u32, value: u32) -> bool {
    if heap.mapped(address) {
        assert_eq!(heap.word(address, 0), value);
        false
    } else {
        heap.map_module(address, Arc::from(value.to_le_bytes()));
        true
    }
}

/// Exercise the binding with two live research scenes, restoring the fixture.
fn check_scene_bindings(heap: &mut Heap, scenes: [(u32, u32); 2], misload: u32) {
    let slots = [
        (misload + 0xe18c + 0x60, misload + 0x1430),
        (AI + 0x341b8 + 0x54, AI + 0x1fa0),
    ];
    let added = slots.map(|(address, value)| map_slot(heap, address, value));
    assert!(heap.blocks.insert(STATE, vec![0; 0x800 / 4]).is_none());
    for (i, super_ai) in SUPER.into_iter().enumerate() {
        assert!(heap
            .blocks
            .insert(super_ai, vec![0xa5a5_a5a5; 0x440 / 4])
            .is_none());
        heap.set_word(super_ai, AI + 0x341b8, 0);
        heap.set_byte(super_ai + 0x430, 0, 0);
        heap.set_word(STATE + 0x774 + i as u32 * 0x68, super_ai, 0);
    }
    for (i, (scene, trf)) in scenes.into_iter().enumerate() {
        assert_eq!(heap.word(scene + 0x130, 0), trf);
        assert_eq!(heap.word(trf + 4, 0), scene);
        let old_index = heap.word(trf + 8, 0);
        set_trf_index_02a30(heap, trf, i as u32);
        let eax = bind_player_research_60ad0(heap, STATE, trf, misload, AI, |_, _| {
            panic!("inactive SuperAI must not refresh")
        })
        .unwrap();
        assert_eq!(eax, trf & !0xff);
        assert_eq!(heap.word(SUPER[i] + 0x42c, 0), trf);
        set_trf_index_02a30(heap, trf, old_index);
    }
    for super_ai in SUPER {
        assert!(heap.blocks.remove(&super_ai).is_some());
    }
    assert!(heap.blocks.remove(&STATE).is_some());
    for ((address, _), added) in slots.into_iter().zip(added) {
        if added {
            assert!(heap.modules.remove(&address).is_some());
        }
    }
}

#[test]
fn bind_stores_before_refresh_and_preserves_eax() {
    let mut heap = Heap::default();
    let super_ai = SUPER[0];
    heap.blocks.insert(super_ai, vec![0x7777_7777; 0x440 / 4]);
    let sub = super_ai + 0x40c;
    let initial = heap.clone();
    assert_eq!(bind_trf_10e00(&mut heap, sub, 0, |_, _| unreachable!()), 0);
    assert_eq!(heap.word(sub + 0x20, 0), 0);
    heap.set_byte(sub + 0x24, 0, 0);
    assert_eq!(
        bind_research_01fa0(&mut heap, super_ai, 0x1234_56ab, |_, _| unreachable!()),
        0x1234_5600
    );
    assert_eq!(heap.word(sub + 0x20, 0), 0x1234_56ab);
    heap.set_byte(sub + 0x24, 0x80, 0);
    let eax = bind_research_01fa0(&mut heap, super_ai, 0x8765_4321, |heap, actual_sub| {
        assert_eq!(actual_sub, sub);
        assert_eq!(heap.word(actual_sub + 0x20, 0), 0x8765_4321);
        0xdead_beef
    });
    assert_eq!(eax, 0xdead_beef);
    let mut expected = initial;
    expected.set_word(sub + 0x20, 0x8765_4321, 0);
    expected.set_byte(sub + 0x24, 0x80, 0);
    assert_eq!(heap, expected);
}

#[test]
fn binding_checks_both_slots_and_routes_two_live_trfs() {
    let mut heap = Heap::default();
    let scenes = [(0x10000, 0x20000), (0x30000, 0x40000)];
    for (scene, trf) in scenes {
        heap.blocks.insert(scene, vec![0x7777_7777; 0x138 / 4]);
        heap.blocks.insert(trf, vec![0x8888_8888; 0x80 / 4]);
        heap.set_word(scene + 0x130, trf, 0);
        heap.set_word(trf, MISLOAD + 0xe18c, 0);
        heap.set_word(trf + 4, scene, 0);
        heap.set_word(trf + 8, u32::MAX, 0);
    }
    let original = heap.clone();
    check_scene_bindings(&mut heap, scenes, MISLOAD);
    assert_eq!(heap, original);
    let check_stop = |heap: &mut Heap, trf: u32, rva: u32| {
        let before = heap.clone();
        assert_eq!(
            bind_player_research_60ad0(heap, STATE, trf, MISLOAD, AI, |_, _| unreachable!()),
            Err(rva)
        );
        assert_eq!(*heap, before);
    };
    check_stop(&mut heap, 0, 0x60ad4);
    check_stop(&mut heap, scenes[0].1 + 0x1000, 0x60ad4);
    heap.map_module(
        MISLOAD + 0xe18c + 0x60,
        Arc::from((MISLOAD + 0x1111).to_le_bytes()),
    );
    check_stop(&mut heap, scenes[0].1, 0x60ad7);
    heap.modules.remove(&(MISLOAD + 0xe18c + 0x60));
    heap.map_module(
        MISLOAD + 0xe18c + 0x60,
        Arc::from((MISLOAD + 0x1430).to_le_bytes()),
    );
    heap.set_word(scenes[0].1 + 8, 0, 0);
    check_stop(&mut heap, scenes[0].1, 0x60ae1);
    heap.blocks.insert(STATE, vec![0; 0x800 / 4]);
    check_stop(&mut heap, scenes[0].1, 0x60ae8);
    heap.set_word(STATE + 0x774, SUPER[0], 0);
    check_stop(&mut heap, scenes[0].1, 0x60ae8);
    heap.blocks.insert(SUPER[0], vec![AI + 0x341b8; 0x440 / 4]);
    heap.map_module(AI + 0x341b8 + 0x54, Arc::from((AI + 0x1111).to_le_bytes()));
    check_stop(&mut heap, scenes[0].1, 0x60aec);
}

#[test]
fn creation_stores_index_before_call_and_result_after() {
    let mut heap = Heap::default();
    let record = 0x10000;
    heap.blocks.insert(record, vec![0x7777_7777; 0x68 / 4]);
    let prepared = [0, 0, 0, 7, 11, 12, 13, 14, 0, 0x1234];
    let mut expected = heap.clone();
    let eax = create_player_super_ai_3933f(&mut heap, record, prepared, |heap, args| {
        assert_eq!(args, prepared);
        assert_eq!(heap.word(record + 0x1c, 0), 7);
        assert_eq!(heap.word(record + 0x50, 0), 0x7777_7777);
        0x8765_4321
    });
    expected.set_word(record + 0x1c, 7, 0);
    expected.set_word(record + 0x50, 0x8765_4321, 0);
    assert_eq!(eax, 0x8765_4321);
    assert_eq!(heap, expected);
}

#[test]
fn deletion_reloads_ai_after_helper_and_never_dereferences_the_trf() {
    let mut heap = Heap::default();
    let [record, helper, first_ai, second_ai, helper_table, ai_table] =
        [0x10000, 0x20000, 0x30000, 0x40000, 0x50000, 0x60000];
    heap.blocks.insert(record, vec![0x7777_7777; 0x68 / 4]);
    heap.blocks.insert(helper, vec![helper_table]);
    heap.blocks.insert(first_ai, vec![ai_table]);
    heap.blocks.insert(second_ai, vec![ai_table]);
    heap.blocks.insert(helper_table, vec![0x1234]);
    heap.blocks.insert(ai_table, vec![0, 0x5678]);
    heap.set_word(record + 0x60, helper, 0);
    heap.set_word(record + 0x50, first_ai, 0);
    heap.set_word(record + 0x18, 0xdead_beef, 0);
    let eax = delete_player_research_39470(
        &mut heap,
        record,
        0xaaaa,
        |heap, method, object, flags| {
            assert_eq!((method, object, flags), (0x1234, helper, 1));
            assert_eq!(heap.word(record + 0x60, 0), helper);
            heap.set_word(record + 0x50, second_ai, 0);
            0x1111
        },
        |heap, method, object| {
            assert_eq!((method, object), (0x5678, second_ai));
            assert_eq!(heap.word(record + 0x60, 0), 0);
            assert_eq!(heap.word(record + 0x50, 0), second_ai);
            0x2222
        },
    );
    assert_eq!(eax, 0x2222);
    assert_eq!(heap.word(record + 0x50, 0), 0);
    assert_eq!(heap.word(record + 0x60, 0), 0);
    assert_eq!(heap.word(record + 0x18, 0), 0xdead_beef);
    assert_eq!(
        delete_player_research_39470(
            &mut heap,
            record,
            0xaaaa,
            |_, _, _, _| unreachable!(),
            |_, _, _| unreachable!()
        ),
        0xaaaa
    );
    heap.set_word(record + 0x60, helper, 0);
    assert_eq!(
        delete_player_research_39470(
            &mut heap,
            record,
            0,
            |_, _, _, _| 0x3333,
            |_, _, _| unreachable!()
        ),
        0x3333
    );
    heap.set_word(record + 0x50, first_ai, 0);
    assert_eq!(
        delete_player_research_39470(
            &mut heap,
            record,
            0,
            |_, _, _, _| unreachable!(),
            |_, _, _| 0x4444
        ),
        0x4444
    );
}
