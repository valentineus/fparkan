use super::*;

#[test]
fn native_growth_copies_only_active_rows_and_zeroes_the_rest() {
    let mut queue = PhysicalRows::from_slots(0x7654_3210, 2, vec![[1; 8], [2; 8], [3; 8]]).unwrap();
    assert_eq!(resize_physical_rows_d460(&mut queue, 2), Ok(()));
    assert_eq!((queue.count(), queue.capacity()), (2, 3));
    assert_eq!(queue.slot(2), Some(&[3; 8]));
    assert_eq!(resize_physical_rows_d460(&mut queue, 4), Ok(()));
    assert_eq!(
        (queue.marker, queue.count(), queue.capacity()),
        (0x7654_3210, 4, 5)
    );
    assert_eq!(
        queue.rows,
        vec![
            Some([1; 8]),
            Some([2; 8]),
            Some([0; 8]),
            Some([0; 8]),
            Some([0; 8])
        ]
    );
}

#[test]
fn failed_allocation_and_wrapping_request_publish_count() {
    let mut queue = PhysicalRows::from_slots(7, 2, vec![[9; 8]; 3]).unwrap();
    let before = queue.rows.clone();
    let mut requested_bytes = None;
    assert_eq!(
        resize(&mut queue, 4, |bytes| {
            requested_bytes = Some(bytes);
            None
        }),
        Ok(())
    );
    assert_eq!(requested_bytes, Some(160));
    assert_eq!((queue.count(), queue.capacity()), (4, 3));
    assert_eq!(queue.rows, before);
    assert_eq!(
        resize(&mut queue, u32::MAX, |_| panic!("unexpected allocation")),
        Ok(())
    );
    assert_eq!((queue.count(), queue.capacity()), (u32::MAX, 3));
}

#[test]
fn negative_request_skips_initialization_after_size_wrap() {
    let mut queue = PhysicalRows::from_slots(7, 1, vec![[9; 8]]).unwrap();
    let mut allocation = None;
    assert_eq!(
        resize(&mut queue, 0x8800_0000, |bytes| {
            allocation = Some(bytes);
            Some(vec![None; (bytes / 32) as usize])
        }),
        Ok(())
    );
    assert_eq!(allocation, Some(32));
    assert_eq!(
        (queue.count(), queue.capacity()),
        (0x8800_0000, 0x8800_0001)
    );
    assert_eq!(queue.rows, vec![Some([9; 8])]);
}

#[test]
fn underallocated_positive_request_reports_the_native_write_boundary() {
    let mut queue = PhysicalRows::new(0);
    assert_eq!(
        resize(&mut queue, 0x0800_0000, |bytes| {
            assert_eq!(bytes, 32);
            Some(vec![None])
        }),
        Err(PhysicalRowsError::UnbackedDestination { index: 1 })
    );
    assert_eq!((queue.count(), queue.capacity()), (0, 0));
}

const MAX_ROWS: usize = 12;
const STEPS: usize = 4;
const REQUEST: usize = 420;
const STEP: usize = 412;
const RESPONSE: usize = STEPS * STEP;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn run_packet(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let marker = word(packet, 0);
    let count = word(packet, 4);
    let capacity = word(packet, 8) as usize;
    let steps = word(packet, 12) as usize;
    let fail_mask = word(packet, 16);
    assert!(capacity <= MAX_ROWS && steps <= STEPS);
    let rows = (0..capacity)
        .map(|row| std::array::from_fn(|i| word(packet, 36 + row * 32 + i * 4)))
        .collect();
    let actions: Vec<_> = (0..steps).map(|i| word(packet, 20 + i * 4)).collect();
    let mut queue = PhysicalRows::from_slots(marker, count, rows).unwrap();
    for (i, action) in actions.into_iter().enumerate() {
        let before = queue.capacity();
        let mut failed_bytes = None;
        if fail_mask & (1 << i) != 0 {
            resize(&mut queue, action, |bytes| {
                failed_bytes = Some(bytes);
                None
            })
            .unwrap();
        } else {
            resize_physical_rows_d460(&mut queue, action).unwrap();
        }
        let out = &mut packet[REQUEST + i * STEP..][..STEP];
        for (j, value) in [
            queue.marker,
            queue.count(),
            queue.capacity(),
            u32::from(before != queue.capacity()),
            u32::from(failed_bytes.is_some()),
            failed_bytes.unwrap_or(0),
            queue.rows.len() as u32,
        ]
        .into_iter()
        .enumerate()
        {
            put(out, j * 4, value);
        }
        for (row, slot) in queue.rows.iter().enumerate() {
            for (j, value) in slot
                .expect("bounded native allocations initialize every row")
                .into_iter()
                .enumerate()
            {
                put(out, 28 + row * 32 + j * 4, value);
            }
        }
    }
    0
}

fn packet(
    count: u32,
    capacity: u32,
    actions: &[u32],
    seed: u32,
    marker: u32,
    fail_mask: u32,
) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in [marker, count, capacity, actions.len() as u32]
        .into_iter()
        .enumerate()
    {
        put(&mut bytes, i * 4, value);
    }
    for (i, value) in actions.iter().copied().enumerate() {
        put(&mut bytes, 20 + i * 4, value);
    }
    put(&mut bytes, 16, fail_mask);
    let mut state = seed;
    for byte in &mut bytes[36..REQUEST] {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *byte = (state >> 24) as u8;
    }
    bytes
}

fn oracle_command() -> std::process::Command {
    let exe = std::env::var_os("FPARKAN_CONTROL_PHYSICAL_ROWS_ORACLE").expect("oracle executable");
    let dll = std::env::var_os("FPARKAN_CONTROL_DLL").expect("Control.dll path");
    let mut command = std::process::Command::new(exe);
    command.arg(dll);
    command
}

#[test]
#[ignore = "requires the SHA-checked x86 control_physical_rows oracle and GOG Control.dll"]
fn physical_rows_match_native() {
    use proptest::prelude::*;
    let cases = (0_u32..=8).prop_flat_map(|capacity| {
        (
            Just(capacity),
            0_u32..=capacity,
            0_usize..=STEPS,
            proptest::array::uniform4(0_u32..=10),
            any::<u32>(),
            any::<u32>(),
            any::<bool>(),
        )
    });
    crate::property::compare(
        "Control.dll RVA 0xd460",
        crate::property::seed(0xd460),
        1024,
        cases,
        |(cap, count, steps, actions, seed, marker, fail)| {
            let fail_mask = if fail && steps != 0 {
                1 << (steps - 1)
            } else {
                0
            };
            packet(count, cap, &actions[..steps], seed, marker, fail_mask)
        },
        |inputs| crate::oracle::standalone_results(oracle_command(), REQUEST, RESPONSE, inputs),
        run_packet,
    );
}

#[test]
#[ignore = "requires the SHA-checked x86 control_physical_rows oracle and GOG Control.dll"]
fn fixed_physical_rows_match_native() {
    let inputs = vec![
        packet(0, 0, &[0, 3, 1, 4], 17, 0x1234, 0),
        packet(2, 3, &[2, 0, 4, 3], 81, 0x5678, 0),
        packet(3, 3, &[3, 4, 5, u32::MAX], 99, 0x9abc, 0),
        packet(2, 3, &[4, 1, 4, 0], 81, 0x5678, 1),
        packet(0, 0, &[0, 0, 2, 0], 11, 0x7654, 0b0101),
        packet(1, 1, &[0x8800_0000], 19, 0xdef0, 0),
    ];
    let results = crate::oracle::standalone_results(oracle_command(), REQUEST, RESPONSE, &inputs);
    for (mut input, (_, expected)) in inputs.into_iter().zip(results) {
        assert_eq!(run_packet(&mut input), 0);
        assert_eq!(input, expected);
    }
}
