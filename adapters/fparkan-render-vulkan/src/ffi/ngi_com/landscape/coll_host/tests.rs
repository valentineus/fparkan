use super::*;

#[test]
fn creation_publishes_primary_interface_and_release_keeps_the_scene_field() {
    const OWNER: u32 = 0x2000_0000;
    let mut heap = Heap::default();
    heap.blocks.insert(OWNER, vec![0xbaad_f00d; 0x7bf8 / 4]);
    heap.map_module(IMAGE + 0x3c170, Arc::from((IMAGE + 0x1cdb0).to_le_bytes()));
    let modules = heap.modules.clone();
    let mut dx7 = Dx7::captured();
    let before = heap.blocks[&OWNER].clone();
    create_edaa(&mut heap, &mut dx7, OWNER, OWNER + 4);
    let coll = heap.word(OWNER + 0x7bf0, 0);
    assert_ne!(coll, 0);
    let mut expected = before;
    expected[0x7bf0 / 4] = coll;
    assert_eq!(heap.blocks[&OWNER], expected);
    assert_eq!(heap.word(coll, 0), IMAGE + 0x3c178);
    assert_eq!(heap.word(coll + 4, 0), IMAGE + 0x3c170);
    assert_eq!(heap.word(coll + 8, 0), OWNER + 4);
    assert_eq!(heap.word(coll + 0x20, 0), 0);
    assert_eq!(heap.word(coll + 0x30, 0), 0);
    assert_eq!(heap.modules, modules);

    release_100b3(&mut heap, &mut dx7, OWNER + 4);
    assert!(!heap.mapped(coll));
    assert_eq!(heap.blocks[&OWNER], expected);
    assert_eq!(dx7.release_log.len(), 1);
    assert_eq!(dx7.release_log[0][1], coll);
    assert_eq!(heap.modules, modules);
}
