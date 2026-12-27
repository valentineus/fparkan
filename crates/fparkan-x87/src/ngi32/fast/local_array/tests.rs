use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

const ONE: u32 = 0x3f80_0000;

fn put(mem: &mut [u8], offset: usize, words: &[u32]) {
    for (chunk, word) in mem[offset..].chunks_exact_mut(4).zip(words) {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
}

fn words(mem: &[u8], offset: usize, count: usize) -> Vec<u32> {
    mem[offset..offset + count * 4]
        .chunks_exact(4)
        .map(|chunk| u32::from_le_bytes(chunk.try_into().unwrap()))
        .collect()
}

fn matrix(mem: &mut [u8]) {
    put(
        mem,
        0,
        &[
            ONE,
            0,
            0,
            1.0f32.to_bits(),
            0,
            ONE,
            0,
            2.0f32.to_bits(),
            0,
            0,
            ONE,
            3.0f32.to_bits(),
        ],
    );
}

fn bits(values: &[f32]) -> Vec<u32> {
    values.iter().map(|v| v.to_bits()).collect()
}

#[test]
fn zero_count_does_not_read_or_change_mxcsr() {
    let mut mem = [];
    let mut mxcsr = 0x1f95;
    assert_eq!(
        local_array_1cbf0(&mut mem, u32::MAX, 1, u32::MAX, 12, 0, &mut mxcsr),
        0
    );
    assert_eq!(mxcsr, 0x1f95);
}

#[test]
fn overlapping_forward_arrays_use_the_previous_store() {
    let mut mem = [0xa5; 128];
    matrix(&mut mem);
    put(&mut mem, 64, &bits(&[10.0, 20.0, 30.0]));
    let mut expected = mem;
    put(
        &mut expected,
        76,
        &bits(&[9.0, 18.0, 27.0, 8.0, 16.0, 24.0, 7.0, 14.0, 21.0]),
    );
    let mut mxcsr = 0x1f80;
    assert_eq!(local_array_1cbf0(&mut mem, 76, 0, 64, 12, 3, &mut mxcsr), 0);
    assert_eq!(mem, expected);
    assert_eq!(mxcsr, 0x1f80);
}

#[test]
fn matrix_is_loaded_once_before_overlapping_destination_stores() {
    let mut mem = [0xa5; 128];
    matrix(&mut mem);
    put(&mut mem, 64, &bits(&[10.0, 20.0, 30.0, 11.0, 22.0, 33.0]));
    let mut expected = mem;
    put(
        &mut expected,
        0,
        &bits(&[9.0, 18.0, 27.0, 10.0, 20.0, 30.0]),
    );
    let mut mxcsr = 0x1f80;
    assert_eq!(local_array_1cbf0(&mut mem, 0, 0, 64, 12, 2, &mut mxcsr), 0);
    assert_eq!(mem, expected);
}

#[test]
fn short_stride_overlaps_destination_words() {
    let mut mem = [0xa5; 128];
    matrix(&mut mem);
    put(&mut mem, 64, &bits(&[10.0, 20.0, 30.0, 40.0, 50.0]));
    let mut expected = mem;
    put(&mut expected, 96, &bits(&[9.0, 19.0, 29.0, 38.0, 47.0]));
    let mut mxcsr = 0x1f80;
    assert_eq!(local_array_1cbf0(&mut mem, 96, 0, 64, 4, 3, &mut mxcsr), 0);
    assert_eq!(mem, expected);
}

#[test]
fn guard_after_movlps_keeps_the_first_eight_bytes() {
    let mut mem = [0xa5; 96];
    matrix(&mut mem);
    put(&mut mem, 64, &bits(&[10.0, 20.0, 30.0]));
    let mut mxcsr = 0x1f80;
    assert!(catch_unwind(AssertUnwindSafe(|| {
        local_array_1cbf0(&mut mem, 88, 0, 64, 12, 1, &mut mxcsr)
    }))
    .is_err());
    assert_eq!(words(&mem, 88, 2), bits(&[9.0, 18.0]));
}

#[test]
fn unused_fourth_lane_updates_mxcsr() {
    let mut mem = [0; 128];
    let huge = 0x7180_0000;
    put(&mut mem, 0, &[ONE, 0, 0, 0, 0, ONE, 0, huge, 0, 0, ONE, 0]);
    put(&mut mem, 64, &[0, 0x7200_0000, 0]);
    let mut mxcsr = 0x1f80;
    assert_eq!(local_array_1cbf0(&mut mem, 96, 0, 64, 12, 1, &mut mxcsr), 0);
    assert_eq!(words(&mem, 96, 3), [0, huge, 0]);
    assert_eq!(mxcsr & 0x28, 0x28);
}

#[test]
fn signaling_nan_is_quieted_and_sets_invalid() {
    let mut mem = [0; 128];
    matrix(&mut mem);
    put(&mut mem, 64, &[0x7f80_0123, 0, 0]);
    let mut mxcsr = 0x1f80;
    local_array_1cbf0(&mut mem, 96, 0, 64, 12, 1, &mut mxcsr);
    assert_eq!(words(&mem, 96, 3), [0x7fc0_0123; 3]);
    assert_ne!(mxcsr & 1, 0);
}

#[test]
#[should_panic(expected = "RVA 0x1cbf0: unaligned")]
fn matrix_requires_movaps_alignment() {
    let mut mem = [0; 128];
    local_array_1cbf0(&mut mem, 96, 1, 64, 12, 1, &mut 0x1f80);
}
