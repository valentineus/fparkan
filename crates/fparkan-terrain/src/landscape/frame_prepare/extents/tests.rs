use super::*;
use proptest::prelude::*;

const FRAME: u32 = 0x4200_0000;
const RECEIVER: u32 = 0x2000_0000;
const GRID: u32 = 0x2100_0000;
const POINTS: u32 = 0x2200_0000;

fn fixture(points: [[f32; 2]; 5], origin: [f32; 2], scale: [f32; 2]) -> (Heap, [u32; 0x6a4 / 4]) {
    let mut heap = Heap::default();
    let mut receiver = vec![0; 0x7a2c / 4];
    receiver[0x7a28 / 4] = GRID;
    heap.blocks.insert(RECEIVER, receiver);
    let mut grid = vec![0; 0x24 / 4];
    for i in 0..2 {
        grid[(4 + 4 * i) / 4] = origin[i].to_bits();
        grid[(0x14 + 4 * i) / 4] = scale[i].to_bits();
    }
    grid[0x1c / 4] = 8;
    grid[0x20 / 4] = 6;
    heap.blocks.insert(GRID, grid);
    let points = points
        .into_iter()
        .flat_map(|[x, y]| [x.to_bits(), y.to_bits(), 0x7fc0_1234])
        .collect();
    heap.blocks.insert(POINTS, points);
    let mut frame = [0x1234_5678; 0x6a4 / 4];
    frame[0x44 / 4] = POINTS;
    frame[0x54 / 4] = 0x40;
    (heap, frame)
}

#[test]
fn scan_updates_in_order_and_clamps_signed_indices() {
    let (mut heap, mut frame) = fixture(
        [
            [9.5, -4.5],
            [11.0, -4.75],
            [14.0, -3.0],
            [12.5, 2.5],
            [11.75, -4.0],
        ],
        [10.0, -5.0],
        [2.0, 4.0],
    );
    let original_heap = heap.clone();
    let mut scratch = [0; 2];
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(3.5f32.to_bits());
    let mut errno = 0;
    assert_eq!(
        extents_1148b(
            &mut heap,
            FRAME,
            &mut frame,
            &mut scratch,
            &mut stack,
            &mut errno,
            RECEIVER
        ),
        Ok(ExtentsPrepared {
            min_x: 0,
            grid: GRID
        })
    );
    assert_eq!(frame[0x30 / 4], 9.5f32.to_bits());
    assert_eq!(frame[0x34 / 4], (-4.75f32).to_bits());
    assert_eq!(frame[0x38 / 4], 14.0f32.to_bits());
    assert_eq!(frame[0x14 / 4], 2.5f32.to_bits());
    assert_eq!(frame[0x18 / 4], 1);
    assert_eq!(frame[0x20 / 4], 7);
    assert_eq!(frame[0x1c / 4], 5);
    assert_eq!(&frame[0x28 / 4..0x30 / 4], &[30, 0]);
    assert_eq!(scratch, [0, (30.0f64.to_bits() >> 32) as u32]);
    assert_eq!(errno, 0);
    assert_eq!(stack.fstp_m32(), 3.5f32.to_bits());
    assert_eq!(heap, original_heap);
}

#[test]
fn negative_points_leave_positive_initial_maxima_and_old_indices() {
    let (mut heap, mut frame) = fixture([[-1.0, -1.0]; 5], [0.0, 0.0], [1.0, 1.0]);
    frame[0x20 / 4] = 3;
    frame[0x1c / 4] = 4;
    let mut scratch = [0; 2];
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    let result = extents_1148b(
        &mut heap,
        FRAME,
        &mut frame,
        &mut scratch,
        &mut stack,
        &mut errno,
        RECEIVER,
    )
    .unwrap();
    assert_eq!(result.min_x, 0);
    assert_eq!(frame[0x18 / 4], 0);
    assert_eq!(frame[0x20 / 4], 3);
    assert_eq!(frame[0x1c / 4], 4);
    assert_eq!(frame[0x38 / 4], 0x0080_0000);
    assert_eq!(frame[0x14 / 4], 0x0080_0000);
}

#[test]
fn negative_y_keeps_the_positive_maximum_with_mixed_x() {
    let (mut heap, mut frame) = fixture(
        [
            [9.5, -4.5],
            [11.0, -4.75],
            [14.0, -3.0],
            [12.5, -2.5],
            [11.75, -4.0],
        ],
        [10.0, -5.0],
        [2.0, 4.0],
    );
    frame[0x1c / 4] = 4;
    let mut scratch = [0; 2];
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    let result = extents_1148b(
        &mut heap,
        FRAME,
        &mut frame,
        &mut scratch,
        &mut stack,
        &mut errno,
        RECEIVER,
    )
    .unwrap();
    assert_eq!(result.min_x, 0);
    assert_eq!(frame[0x18 / 4], 1);
    assert_eq!(frame[0x20 / 4], 7);
    assert_eq!(frame[0x1c / 4], 4);
    assert_eq!(frame[0x14 / 4], 0x0080_0000);
    assert_eq!(&frame[0x28 / 4..0x30 / 4], &[8, 0]);
    assert_eq!(scratch, [0, (8.0f64.to_bits() >> 32) as u32]);
}

#[test]
fn unordered_minimum_converts_nan_and_preserves_errno() {
    let (mut heap, mut frame) = fixture([[f32::NAN, 0.0]; 5], [0.0, 0.0], [1.0, 1.0]);
    frame[0x20 / 4] = 3;
    frame[0x1c / 4] = 4;
    let mut scratch = [0; 2];
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    let result = extents_1148b(
        &mut heap,
        FRAME,
        &mut frame,
        &mut scratch,
        &mut stack,
        &mut errno,
        RECEIVER,
    )
    .unwrap();
    assert_eq!(result.min_x, 0);
    assert_eq!(frame[0x30 / 4], f32::NAN.to_bits());
    assert_eq!(frame[0x38 / 4], 0x0080_0000);
    assert_eq!(frame[0x20 / 4], 3);
    assert_eq!(errno, 0x21);
}

#[test]
fn missing_grid_keeps_the_first_extremum_and_loaded_x87_value() {
    let (mut heap, mut frame) = fixture([[2.0, 3.0]; 5], [0.0, 0.0], [1.0, 1.0]);
    let mut scratch = [0xaaaa_aaaa, 0xbbbb_bbbb];
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    assert_eq!(
        extents_1148b(
            &mut heap,
            FRAME,
            &mut frame,
            &mut scratch,
            &mut stack,
            &mut errno,
            0
        ),
        Err(LightError::Read {
            rva: 0x114d0,
            address: 0x7a28
        })
    );
    assert_eq!(frame[0x30 / 4], 2.0f32.to_bits());
    assert_eq!(frame[0x34 / 4], 0x7f7f_ffff);
    assert_eq!(scratch, [0xaaaa_aaaa, 0xbbbb_bbbb]);
    assert_eq!(stack.fstp_m32(), 2.0f32.to_bits());
}

#[test]
fn point_reads_observe_the_floor_scratch_when_it_aliases_the_frame() {
    let (mut heap, mut frame) = fixture([[0.0, 0.0]; 5], [0.0, 0.0], [1.0, 1.0]);
    frame[0x44 / 4] = FRAME + 0x28;
    frame[0x28 / 4] = 2.0f32.to_bits();
    frame[0x2c / 4] = 5.0f32.to_bits();
    let mut scratch = [0; 2];
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    extents_1148b(
        &mut heap,
        FRAME,
        &mut frame,
        &mut scratch,
        &mut stack,
        &mut errno,
        RECEIVER,
    )
    .unwrap();
    // The first FISTP overwrites S+0x28..S+0x2f before the Y load.
    assert_eq!(frame[0x34 / 4], 0);
    assert_eq!(frame[0x18 / 4], 0);
}

#[test]
fn zero_grid_dimensions_produce_negative_upper_bounds() {
    let (mut heap, mut frame) = fixture([[1.0, 2.0]; 5], [0.0, 0.0], [1.0, 1.0]);
    let grid = heap.blocks.get_mut(&GRID).unwrap();
    grid[0x1c / 4] = 0;
    grid[0x20 / 4] = 0;
    let mut scratch = [0; 2];
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    let result = extents_1148b(
        &mut heap,
        FRAME,
        &mut frame,
        &mut scratch,
        &mut stack,
        &mut errno,
        RECEIVER,
    )
    .unwrap();
    assert_eq!(result.min_x, u32::MAX);
    assert_eq!(frame[0x18 / 4], u32::MAX);
    assert_eq!(frame[0x20 / 4], u32::MAX);
    assert_eq!(frame[0x1c / 4], u32::MAX);
}

#[test]
fn floor_argument_can_alias_the_live_point_and_grid_pointer() {
    let (mut heap, mut frame) = fixture([[0.0, 0.0]; 5], [0.0, 0.0], [1.0, 1.0]);
    frame[0x44 / 4] = FRAME - 8;
    let mut scratch = [GRID, 3.0f32.to_bits()];
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    let receiver = (FRAME - 8).wrapping_sub(0x7a28);
    assert_eq!(
        extents_1148b(
            &mut heap,
            FRAME,
            &mut frame,
            &mut scratch,
            &mut stack,
            &mut errno,
            receiver
        ),
        Err(LightError::Read {
            rva: 0x11509,
            address: 8
        })
    );
    assert_eq!(frame[0x30 / 4], GRID);
    assert_eq!(frame[0x34 / 4], 0x7f7f_ffff);
    assert_eq!(&frame[0x28 / 4..0x30 / 4], &[0, 0]);
    assert_eq!(scratch, [0, 0x3c20_0000]);
    assert_eq!(stack.fstp_m32(), 0x3c20_0000);
}

proptest! {
    #[test]
    fn integral_points_match_signed_grid_bounds(points in prop::array::uniform10(-16i16..=20)) {
        let pairs = std::array::from_fn(|i| [points[2 * i] as f32, points[2 * i + 1] as f32]);
        let (mut heap, mut frame) = fixture(pairs, [2.0, -3.0], [2.0, 4.0]);
        frame[0x20 / 4] = 3;
        frame[0x1c / 4] = 4;
        let mut scratch = [0; 2];
        let mut stack = X87Stack::EMPTY;
        let mut errno = 0;
        let result = extents_1148b(&mut heap, FRAME, &mut frame, &mut scratch, &mut stack, &mut errno, RECEIVER).unwrap();
        let min_x = (0..5).map(|i| i32::from(points[2 * i])).min().unwrap();
        let min_y = (0..5).map(|i| i32::from(points[2 * i + 1])).min().unwrap();
        let max_x = (0..5).map(|i| i32::from(points[2 * i])).max().unwrap();
        let max_y = (0..5).map(|i| i32::from(points[2 * i + 1])).max().unwrap();
        let expected_max_x = if max_x > 0 { ((max_x - 2) * 2).clamp(0, 7) } else { 3 };
        let expected_max_y = if max_y > 0 { ((max_y + 3) * 4).clamp(0, 5) } else { 4 };
        prop_assert_eq!(result.min_x, ((min_x - 2) * 2).clamp(0, 7) as u32);
        prop_assert_eq!(frame[0x18 / 4], ((min_y + 3) * 4).clamp(0, 5) as u32);
        prop_assert_eq!(frame[0x20 / 4], expected_max_x as u32);
        prop_assert_eq!(frame[0x1c / 4], expected_max_y as u32);
        prop_assert_eq!(errno, 0);
    }
}
