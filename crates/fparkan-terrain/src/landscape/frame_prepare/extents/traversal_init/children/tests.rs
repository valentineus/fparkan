use super::*;

const IMAGE: u32 = 0x1000_0000;
const FRAME: u32 = 0x4200_0000;
const SCENE: u32 = 0x3100_0004;
const TABLE: u32 = 0x3200_0000;
const LIST: u32 = 0x3300_0000;
const CHILD: u32 = 0x3400_0000;
const CHILD_TABLE: u32 = 0x3500_0000;
const METHOD: u32 = 0x3600_0000;
const SAVED_ESI: u32 = 0x1234_5678;

fn fixture(count: u32) -> (Heap, [u32; 0x6a4 / 4], [u32; 4]) {
    let mut heap = Heap::default();
    heap.blocks.insert(SCENE, vec![TABLE, 0, 0, 0, LIST, count]);
    let mut table = vec![0; 7];
    table[6] = IMAGE + 0x54c40;
    heap.blocks.insert(TABLE, table);
    heap.blocks.insert(LIST, vec![CHILD]);
    heap.blocks.insert(CHILD, vec![CHILD_TABLE]);
    let mut child_table = vec![0; 12];
    child_table[11] = METHOD;
    heap.blocks.insert(CHILD_TABLE, child_table);
    (heap, [0xcccc_cccc; 0x6a4 / 4], [1, 2, 3, 4])
}

#[test]
fn signed_count_controls_the_first_child_call() {
    for count in [0, 0x8000_0000, u32::MAX, 1, i32::MAX as u32] {
        let (mut heap, mut frame, mut arguments) = fixture(count);
        let result = children_11737(
            &mut heap,
            FRAME,
            &mut frame,
            &mut arguments,
            IMAGE,
            SCENE - 4,
            SAVED_ESI,
        )
        .unwrap();
        let expected = if (count as i32) <= 0 {
            ChildrenPrepared::Skip { count }
        } else {
            ChildrenPrepared::FirstCall {
                count,
                list: LIST,
                child: CHILD,
                table: CHILD_TABLE,
                method: METHOD,
            }
        };
        assert_eq!(result, expected);
        assert_eq!(frame[0x58 / 4], LIST);
        assert_eq!(arguments, [SAVED_ESI, IMAGE + 0x1174c, SCENE, FRAME + 0x58]);
    }
}

#[test]
fn output_can_alias_the_scene_count() {
    let (mut heap, mut frame, mut arguments) = fixture(0);
    let scene = FRAME + 0x44;
    frame[0x44 / 4] = TABLE;
    frame[0x54 / 4] = 0x8000_1000;
    frame[0x58 / 4] = 7;
    let result = children_11737(
        &mut heap,
        FRAME,
        &mut frame,
        &mut arguments,
        IMAGE,
        scene - 4,
        SAVED_ESI,
    );
    assert_eq!(result, Ok(ChildrenPrepared::Skip { count: 0x8000_1000 }));
    assert_eq!(frame[0x58 / 4], 0x8000_1000);
    assert_eq!(arguments, [SAVED_ESI, IMAGE + 0x1174c, scene, FRAME + 0x58]);
}

#[test]
fn table_is_loaded_before_the_scene_argument_overwrites_it() {
    let (mut heap, mut frame, mut arguments) = fixture(0);
    let scene = FRAME - 8;
    arguments[2] = TABLE;
    frame[8 / 4] = LIST;
    frame[0xc / 4] = 0;
    let result = children_11737(
        &mut heap,
        FRAME,
        &mut frame,
        &mut arguments,
        IMAGE,
        scene - 4,
        SAVED_ESI,
    );
    assert_eq!(result, Ok(ChildrenPrepared::Skip { count: 0 }));
    assert_eq!(frame[0x58 / 4], LIST);
    assert_eq!(arguments, [SAVED_ESI, IMAGE + 0x1174c, scene, FRAME + 0x58]);
}

#[test]
fn unknown_scene_method_keeps_the_call_arguments() {
    let (mut heap, mut frame, mut arguments) = fixture(1);
    heap.blocks.get_mut(&TABLE).unwrap()[6] = METHOD;
    assert_eq!(
        children_11737(
            &mut heap,
            FRAME,
            &mut frame,
            &mut arguments,
            IMAGE,
            SCENE - 4,
            SAVED_ESI
        ),
        Err(LightError::MissingBinding {
            rva: 0x11749,
            receiver: SCENE,
            slot: METHOD
        })
    );
    assert_eq!(arguments, [1, IMAGE + 0x1174c, SCENE, FRAME + 0x58]);
    assert_eq!(frame[0x58 / 4], 0xcccc_cccc);
}

#[test]
fn unreadable_method_faults_after_the_pushes_before_call() {
    let (mut heap, mut frame, mut arguments) = fixture(1);
    heap.blocks.get_mut(&SCENE).unwrap()[0] = 0xdead_0000;
    assert_eq!(
        children_11737(
            &mut heap,
            FRAME,
            &mut frame,
            &mut arguments,
            IMAGE,
            SCENE - 4,
            SAVED_ESI
        ),
        Err(LightError::Read {
            rva: 0x11749,
            address: 0xdead_0018
        })
    );
    assert_eq!(arguments, [1, 2, SCENE, FRAME + 0x58]);
}

#[test]
fn null_output_stops_at_the_report_before_reading_the_list() {
    let (mut heap, mut frame, mut arguments) = fixture(0);
    heap.blocks.insert(SCENE, vec![TABLE]);
    let base = 0xffff_ffa8;
    assert_eq!(
        children_11737(
            &mut heap,
            base,
            &mut frame,
            &mut arguments,
            IMAGE,
            SCENE - 4,
            SAVED_ESI
        ),
        Err(LightError::MissingBinding {
            rva: 0x54c4e,
            receiver: IMAGE + 0x6e8ec,
            slot: 0x54830,
        })
    );
    assert_eq!(arguments, [SAVED_ESI, IMAGE + 0x1174c, SCENE, 0]);
    assert_eq!(frame, [0xcccc_cccc; 0x6a4 / 4]);
}

#[test]
fn first_child_fault_retains_the_published_list() {
    let (mut heap, mut frame, mut arguments) = fixture(1);
    heap.blocks.get_mut(&LIST).unwrap()[0] = 0xdead_0000;
    assert_eq!(
        children_11737(
            &mut heap,
            FRAME,
            &mut frame,
            &mut arguments,
            IMAGE,
            SCENE - 4,
            SAVED_ESI
        ),
        Err(LightError::Read {
            rva: 0x1175b,
            address: 0xdead_0000
        })
    );
    assert_eq!(frame[0x58 / 4], LIST);
    assert_eq!(arguments, [SAVED_ESI, IMAGE + 0x1174c, SCENE, FRAME + 0x58]);
}
