use super::*;
use crate::misload::construct_scene_04be0;

#[test]
fn allocation_stops_preserve_prior_writes_and_only_call_the_reached_allocators() {
    let (mut heap, mut host, mut stack) = fixture(synthetic_without(None));
    map_research_slots(&mut heap);
    let args = [0, PATH, 0, 0];
    let mut expected_heap = heap.clone();
    let expected_stack = stack;
    let trf = host.next;
    expected_heap
        .blocks
        .insert(trf, vec![0xbaad_f00d; 0x80 / 4]);
    construct_trf_028d0(&mut expected_heap, trf, 0, IMAGE);

    host.refuse_allocation_at = Some(0x261c);
    assert_eq!(
        load_research_025f0(&mut heap, &mut host, &mut stack, IMAGE, args),
        Err(0x2693)
    );
    assert_eq!(
        host.events,
        [
            Event::Allocate(0x138, 0x261c),
            Event::Allocate(0x80, 0x266d)
        ]
    );
    assert_eq!(heap, expected_heap);
    assert_eq!(stack, expected_stack);

    let (mut heap, mut host, mut stack) = fixture(synthetic_without(None));
    map_research_slots(&mut heap);
    let mut expected_heap = heap.clone();
    let mut expected_stack = stack;
    let scene = host.next;
    let array = scene + 0x10000;
    expected_heap
        .blocks
        .insert(scene, vec![0xbaad_f00d; 0x138 / 4]);
    expected_heap
        .blocks
        .insert(array, vec![0xbaad_f00d; 0x28 / 4]);
    construct_scene_04be0(
        &mut expected_heap,
        &mut expected_stack,
        scene,
        0,
        0,
        IMAGE,
        |_, size, rva| {
            assert_eq!((size, rva), (0x28, 0x4bec));
            array
        },
    );
    for (offset, word) in [(0, IMAGE + 0xe130), (0x130, 0), (0x134, u32::MAX)] {
        expected_heap.set_word(scene + offset, word, 0);
    }
    host.refuse_allocation_at = Some(0x266d);
    assert_eq!(
        load_research_025f0(&mut heap, &mut host, &mut stack, IMAGE, args),
        Err(0x2699)
    );
    assert_eq!(
        host.events,
        [
            Event::Allocate(0x138, 0x261c),
            Event::Allocate(0x28, 0x4bec),
            Event::Allocate(0x80, 0x266d)
        ]
    );
    assert_eq!(heap, expected_heap);
    assert_eq!(stack, expected_stack);
}

#[test]
fn network_mode_stop_leaves_the_loaded_scene_owned_by_the_host() {
    let (mut heap, mut host, mut stack) = fixture(synthetic_without(None));
    map_research_slots(&mut heap);
    let initial_heap = heap.clone();
    let mut expected_heap = heap.clone();
    let mut expected_stack = stack;
    let (_, mut expected_host, _) = fixture(synthetic_without(None));
    let args = [0, PATH, 0, 0];
    let scene = load_research_025f0(
        &mut expected_heap,
        &mut expected_host,
        &mut expected_stack,
        IMAGE,
        args,
    )
    .unwrap();
    assert_ne!(scene, 0);

    host.mode = 0;
    assert_eq!(
        load_research_025f0(&mut heap, &mut host, &mut stack, IMAGE, args),
        Err(0x3402)
    );
    assert_eq!(host.events, expected_host.events);
    assert_eq!(host.events.last(), Some(&Event::Mode(0x33e8)));
    assert!(!host
        .events
        .iter()
        .any(|event| matches!(event, Event::Free(..) | Event::Release(..))));
    assert_eq!(heap, expected_heap);
    assert_eq!(stack, expected_stack);
    assert_eq!(heap.word(LIB + 0x14, 0), 1);

    // Cleanup belongs to the caller after it handles the stopped load.
    assert_eq!(
        delete_scene_04cf0(&mut heap, &mut host, IMAGE, scene),
        Ok(0)
    );
    assert_eq!(heap, initial_heap);
}
