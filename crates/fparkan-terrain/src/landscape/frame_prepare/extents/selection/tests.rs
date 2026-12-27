use super::*;

const FRAME: u32 = 0x4200_0000;
const RECEIVER: u32 = 0x2000_0000;
const GRID: u32 = 0x2100_0000;
const POINT: u32 = 0x2200_0000;

fn fixture(point: [f32; 2]) -> (Heap, [u32; 0x6a4 / 4]) {
    let mut heap = Heap::default();
    let mut receiver = vec![0; 0x7a2c / 4];
    receiver[0x7a28 / 4] = GRID;
    heap.blocks.insert(RECEIVER, receiver);
    let mut grid = vec![0; 0x24 / 4];
    grid[0x14 / 4] = 1.0f32.to_bits();
    grid[0x18 / 4] = 1.0f32.to_bits();
    grid[0x1c / 4] = 10;
    grid[0x20 / 4] = 12;
    heap.blocks.insert(GRID, grid);
    heap.blocks.insert(POINT, point.map(f32::to_bits).to_vec());
    let mut frame = [0x1234_5678; 0x6a4 / 4];
    frame[0x44 / 4] = POINT;
    frame[0x18 / 4] = 3;
    frame[0x1c / 4] = 9;
    frame[0x20 / 4] = 8;
    (heap, frame)
}

fn extents() -> ExtentsPrepared {
    ExtentsPrepared {
        min_x: 2,
        grid: GRID,
    }
}

#[test]
fn both_directions_and_ties_choose_the_native_start() {
    for (point, expected, steps, starts, cell) in [
        (
            [3.75, 4.5],
            SelectionPrepared {
                eax: 3,
                ebx: 2,
                ecx: 3,
                edx: 9,
                esi: 1,
                edi: 49,
            },
            [1, 1],
            [3, 9],
            [3, 4, 40],
        ),
        (
            [7.75, 8.5],
            SelectionPrepared {
                eax: 9,
                ebx: 8,
                ecx: 3,
                edx: 9,
                esi: 5,
                edi: 49,
            },
            [u32::MAX, u32::MAX],
            [9, 3],
            [7, 8, 92],
        ),
        (
            [5.0, 6.0],
            SelectionPrepared {
                eax: 3,
                ebx: 2,
                ecx: 3,
                edx: 9,
                esi: 3,
                edi: 49,
            },
            [1, 1],
            [3, 9],
            [5, 6, 66],
        ),
    ] {
        let (mut heap, mut frame) = fixture(point);
        let original_heap = heap.clone();
        let mut scratch = [0x1111_1111, 0x2222_2222];
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(3.5f32.to_bits());
        let mut errno = 2;
        assert_eq!(
            select_11616(
                &mut heap,
                FRAME,
                &mut frame,
                &mut scratch,
                &mut stack,
                &mut errno,
                RECEIVER,
                extents()
            ),
            Ok(expected)
        );
        assert_eq!(frame[0x34 / 4], steps[0]);
        assert_eq!(frame[0x20 / 4], steps[1]);
        assert_eq!(frame[0x38 / 4], starts[0]);
        assert_eq!(frame[0x14 / 4], starts[1]);
        assert_eq!(frame[0x1c / 4], expected.eax);
        assert_eq!([frame[0x6c / 4], frame[0x64 / 4], frame[0x68 / 4]], cell);
        assert_eq!(&frame[0x28 / 4..0x30 / 4], &[cell[1], 0]);
        let bits = (point[1] as f64).to_bits();
        assert_eq!(scratch, [bits as u32, (bits >> 32) as u32]);
        assert_eq!(stack.fstp_m32(), 3.5f32.to_bits());
        assert_eq!(errno, 2);
        assert_eq!(heap, original_heap);
    }
}

#[test]
fn first_grid_reload_fault_keeps_the_floor_on_the_stack() {
    let (mut heap, mut frame) = fixture([3.75, 4.5]);
    let mut scratch = [0; 2];
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    assert_eq!(
        select_11616(
            &mut heap,
            FRAME,
            &mut frame,
            &mut scratch,
            &mut stack,
            &mut errno,
            0,
            extents()
        ),
        Err(LightError::Read {
            rva: 0x11646,
            address: 0x7a28
        })
    );
    assert_eq!(&frame[0x28 / 4..0x30 / 4], &[0x1234_5678; 2]);
    assert_eq!(stack.fistp_m64(), 3);
    let bits = 3.75f64.to_bits();
    assert_eq!(scratch, [bits as u32, (bits >> 32) as u32]);
}

#[test]
fn first_integer_store_can_change_the_second_point_load() {
    let (mut heap, mut frame) = fixture([0.0, 0.0]);
    frame[0x44 / 4] = FRAME + 0x24;
    frame[0x24 / 4] = 3.75f32.to_bits();
    frame[0x28 / 4] = 8.25f32.to_bits();
    let mut scratch = [0; 2];
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    let result = select_11616(
        &mut heap,
        FRAME,
        &mut frame,
        &mut scratch,
        &mut stack,
        &mut errno,
        RECEIVER,
        extents(),
    )
    .unwrap();
    assert_eq!(frame[0x6c / 4], 3);
    assert_eq!(frame[0x64 / 4], 0);
    assert_eq!(frame[0x68 / 4], 36);
    assert_eq!(result.edi, 49);
    let bits = (f32::from_bits(3) as f64).to_bits();
    assert_eq!(scratch, [bits as u32, (bits >> 32) as u32]);
}

#[test]
fn floor_argument_can_replace_the_second_point_word() {
    let (mut heap, mut frame) = fixture([0.0, 0.0]);
    frame[0x44 / 4] = FRAME - 8;
    let mut scratch = [3.75f32.to_bits(), 8.25f32.to_bits()];
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    select_11616(
        &mut heap,
        FRAME,
        &mut frame,
        &mut scratch,
        &mut stack,
        &mut errno,
        RECEIVER,
        extents(),
    )
    .unwrap();
    assert_eq!(frame[0x6c / 4], 3);
    // The high word of binary64 3.75 is binary32 2.21875.
    assert_eq!(frame[0x64 / 4], 2);
    assert_eq!(frame[0x68 / 4], 38);
}

#[test]
fn second_grid_reload_precedes_the_second_integer_store() {
    let (mut heap, mut frame) = fixture([3.75, 4.5]);
    frame[0x28 / 4] = GRID;
    let receiver = (FRAME + 0x28).wrapping_sub(0x7a28);
    let mut scratch = [0; 2];
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    assert_eq!(
        select_11616(
            &mut heap,
            FRAME,
            &mut frame,
            &mut scratch,
            &mut stack,
            &mut errno,
            receiver,
            extents()
        ),
        Err(LightError::Read {
            rva: 0x11676,
            address: 0x23
        })
    );
    assert_eq!(frame[0x6c / 4], 3);
    assert_eq!(&frame[0x28 / 4..0x30 / 4], &[4, 0]);
    assert_eq!(frame[0x64 / 4], 0x1234_5678);
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);
}
