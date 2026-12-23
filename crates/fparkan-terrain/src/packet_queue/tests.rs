use super::*;
use fparkan_x87::{fld32, fld64};
use std::str::SplitWhitespace;

// GOG Terrain.dll, s7j-queue.txt. Rows P 1..6 never reach 0x25b40;
// all three nonzero table selectors address the second queue.
const PACKET_VECTORS: &str = r#"
P 7 00000001 00000004 00000006 00000000 3f800000 0 ffffffff 0 0 00000000
P 8 00000001 00000004 00000006 80000000 3f800000 0 ffffffff 0 0 00000000
P 9 00000001 00000004 00000006 7fc12345 3f800000 0 ffffffff 0 0 00000000
P 10 00000001 00000004 00000006 ff812345 3f800000 0 ffffffff 0 0 00000000
P 11 00000001 00000004 00000006 00000001 3f800000 0 00000000 1 1 3f800000 11
P 12 00000001 00000004 00000006 80000001 3f800000 0 00000000 2 1 3f800000 12 11
P 13 00000001 00000004 00000006 7f800000 3f800000 0 00000000 3 1 3f800000 13 12 11
P 14 00000001 00000004 00000006 ff800000 3f800000 0 00000001 4 1 3f800000 13 14 12 11
P 15 00000001 00000004 00000006 bf800000 3f800000 0 00000001 5 1 3f800000 13 15 14 12 11
P 16 00000000 00000004 00000006 3f800000 40000000 0 00000000 1 1 40000000 16
P 17 00000000 00000004 00000006 3f800000 3f800000 0 00000001 2 1 3f800000 16 17
CLEAR 5
P 18 00000001 00000004 00000006 3f800000 41100000 0 00000000 1 1 41100000 18
P 19 00000001 00000004 00000006 3f800000 41100000 0 00000000 2 1 41100000 19 18
P 20 00000001 00000004 00000006 3f800000 41000000 0 00000002 3 1 41000000 19 18 20
P 21 00000001 00000004 00000006 3f800000 40e00000 0 00000003 4 1 40e00000 19 18 20 21
P 22 00000001 00000004 00000006 3f800000 41100000 0 00000001 5 1 41100000 19 22 18 20 21
P 23 00000001 00000004 00000006 3f800000 41000000 0 00000003 6 1 41000000 19 22 18 23 20 21
P 24 00000001 00000004 00000006 3f800000 41100000 0 00000002 7 1 41100000 19 22 24 18 23 20 21
P 25 00000001 00000004 00000006 3f800000 41200000 0 00000000 8 1 41200000 25 19 22 24 18 23 20 21
P 26 00000001 00000004 00000006 3f800000 bf800000 0 00000008 9 1 bf800000 25 19 22 24 18 23 20 21 26
P 27 00000001 00000004 00000006 3f800000 41300000 0 00000000 10 1 41300000 27 25 19 22 24 18 23 20 21 26
P 28 00000001 00000004 00000006 3f800000 40800000 0 00000009 11 1 40800000 27 25 19 22 24 18 23 20 21 28 26
P 29 00000001 00000004 00000006 3f800000 00000000 0 0000000a 12 1 00000000 27 25 19 22 24 18 23 20 21 28 29 26
P 30 00000001 00000004 00000006 3f800000 80000000 0 0000000a 13 1 80000000 27 25 19 22 24 18 23 20 21 28 30 29 26
P 31 00000001 00000004 00000006 3f800000 41000000 0 00000006 14 1 41000000 27 25 19 22 24 18 31 23 20 21 28 30 29 26
CLEAR 14
P 32 00000002 00000004 00000006 00000001 00000000 0 00000000 1 1 00000000 32
P 33 00000002 00000004 00000006 00000001 7fc12345 0 00000001 2 1 7fc12345 32 33
P 34 00000002 00000004 00000006 00000001 ff812345 0 00000000 3 1 ffc12345 34 32 33
P 35 00000002 00000004 00000006 00000001 7f800000 0 00000001 4 1 7f800000 34 35 32 33
P 36 00000002 00000004 00000006 00000001 ff800000 0 00000004 5 1 ff800000 34 35 32 33 36
P 37 00000002 00000004 00000006 00000001 41000000 0 00000000 6 1 41000000 37 34 35 32 33 36
P 38 00000002 00000004 00000006 00000001 7f800000 0 00000002 7 1 7f800000 37 34 38 35 32 33 36
CLEAR 7
P 39 80000000 00000004 00000006 00000001 7f800000 0 00000000 1 1 7f800000 39
P 40 80000000 00000004 00000006 00000001 7f800000 0 00000000 2 1 7f800000 40 39
P 41 80000000 00000004 00000006 00000001 ff800000 0 00000002 3 1 ff800000 40 39 41
P 42 80000000 00000004 00000006 00000001 7f800000 0 00000001 4 1 7f800000 40 42 39 41
P 43 80000000 00000004 00000006 00000001 7fc56789 0 00000001 5 1 7fc56789 40 43 42 39 41
CLEAR 5
P 44 00000001 00000004 00000006 00000001 00000000 0 00000000 1 1 00000000 44
P 45 00000001 00000004 00000006 00000001 00000000 1 00000001 2 1 80000000 44 45
P 46 00000001 00000004 00000006 00000001 00000000 2 00000000 3 1 00000000 46 44 45
CLEAR 3
P 47 00000001 00000004 00000006 00000001 3f800000 0 00000000 1 1 3f800000 47
P 48 00000001 00000004 00000006 00000001 00000000 3 00000001 2 1 3f800000 47 48
CLEAR 2
P 49 00000001 00000004 00000006 00000001 7f800000 0 00000000 1 1 7f800000 49
P 50 00000001 00000004 00000006 00000001 00000000 4 00000001 2 1 7f800000 49 50
CLEAR 2
P 51 00000001 80000000 ffffffff 3f800000 00000000 0 00000000 1 1 00000000 51
P 52 00000001 80000000 ffffffff 3f800000 40400000 0 00000000 2 1 40400000 52 51
P 53 00000001 80000000 ffffffff 3f800000 40e00000 0 00000000 3 1 40e00000 53 52 51
P 54 00000001 80000000 ffffffff 3f800000 40400000 0 00000001 4 1 40400000 53 54 52 51
P 55 00000001 80000000 ffffffff 3f800000 3f800000 0 00000003 5 1 3f800000 53 54 52 55 51
P 56 00000001 80000000 ffffffff 3f800000 40a00000 0 00000001 6 1 40a00000 53 56 54 52 55 51
P 57 00000001 80000000 ffffffff 3f800000 c1100000 0 00000006 7 1 c1100000 53 56 54 52 55 51 57
P 58 00000001 80000000 ffffffff 3f800000 40c00000 0 00000001 8 1 40c00000 53 58 56 54 52 55 51 57
P 59 00000001 80000000 ffffffff 3f800000 40a00000 0 00000002 9 1 40a00000 53 58 59 56 54 52 55 51 57
P 60 00000001 80000000 ffffffff 3f800000 40c00000 0 00000001 10 1 40c00000 53 60 58 59 56 54 52 55 51 57
P 61 00000001 80000000 ffffffff 3f800000 00000000 0 00000008 11 1 00000000 53 60 58 59 56 54 52 55 61 51 57
P 62 00000001 80000000 ffffffff 3f800000 3f800000 0 00000007 12 1 3f800000 53 60 58 59 56 54 52 62 55 61 51 57
P 63 00000001 80000000 ffffffff 3f800000 40800000 0 00000005 13 1 40800000 53 60 58 59 56 63 54 52 62 55 61 51 57
P 64 00000001 80000000 ffffffff 3f800000 40800000 0 00000005 14 1 40800000 53 60 58 59 56 64 63 54 52 62 55 61 51 57
CLEAR 14
P 65 00000001 00000004 00000006 3f800000 40400000 0 00000000 1 1 40400000 65
P 66 00000001 00000004 00000006 3f800000 40400000 0 00000000 2 1 40400000 66 65
P 67 00000001 00000004 00000006 3f800000 40000000 0 00000002 3 1 40000000 66 65 67
P 68 00000001 00000004 00000006 3f800000 40000000 0 00000002 4 1 40000000 66 65 68 67
P 69 00000001 00000004 00000006 3f800000 40000000 0 00000002 5 1 40000000 66 65 69 68 67
P 70 00000001 00000004 00000006 3f800000 40400000 0 00000000 6 1 40400000 70 66 65 69 68 67
LARGE 258 3 258 256 1
"#;

fn decimal(fields: &mut SplitWhitespace<'_>) -> u32 {
    fields.next().unwrap().parse().unwrap()
}

fn hex(fields: &mut SplitWhitespace<'_>) -> u32 {
    u32::from_str_radix(fields.next().unwrap(), 16).unwrap()
}

#[test]
fn packet_queue_submit_matches_native_dll_vectors() {
    let mut queues = [SortedPackets::new_1f8b0(), SortedPackets::new_1f8b0()];
    for line in PACKET_VECTORS.lines().filter(|line| !line.is_empty()) {
        let mut fields = line.split_whitespace();
        match fields.next().unwrap() {
            "P" => {
                let packet = decimal(&mut fields);
                let table = hex(&mut fields);
                let vertex_count = hex(&mut fields);
                let index_count = hex(&mut fields);
                assert_ne!(vertex_count, 0);
                assert_ne!(index_count, 0);
                let alpha = hex(&mut fields);
                let key32 = hex(&mut fields);
                let mode = decimal(&mut fields);
                let position = hex(&mut fields);
                let count = decimal(&mut fields);
                let expected_calls = decimal(&mut fields);
                let expected_key = hex(&mut fields);
                let order: Vec<u32> = fields.map(|id| id.parse().unwrap()).collect();
                let queue = &mut queues[usize::from(table != 0)];

                let previous = queue.entries().to_vec();
                let mut calls = 0;
                let al = queue
                    .submit_25b40(packet, alpha, || {
                        calls += 1;
                        match mode {
                            0 => fld32(f32::from_bits(key32)),
                            1 => fld64(-1e-50),
                            2 => fld64(1e-50),
                            3 => fld64(1.0 - 1e-9),
                            4 => fld64(1e45),
                            _ => unreachable!(),
                        }
                    })
                    .unwrap();
                assert_eq!(al, 0, "{line}");
                assert_eq!(calls, expected_calls, "{line}");
                assert_eq!(queue.count_1e470(), count, "{line}");
                let mut expected = previous;
                if position != u32::MAX {
                    expected.insert(position as usize, [packet, expected_key]);
                }
                assert_eq!(queue.entries(), expected, "{line}");
                assert_eq!(
                    queue
                        .entries()
                        .iter()
                        .map(|pair| pair[0])
                        .collect::<Vec<_>>(),
                    order,
                    "{line}",
                );
            }
            "CLEAR" => {
                assert_eq!(queues[1].count_1e470(), decimal(&mut fields));
                queues[1].clear_1e4a0();
                assert_eq!(queues[1].count_1e470(), 0);
                assert_eq!(queues[0].entries(), [[16, 0x40000000], [17, 0x3f800000]]);
            }
            "LARGE" => {
                let count = decimal(&mut fields);
                let expected = std::array::from_fn::<_, 4, _>(|_| decimal(&mut fields));
                queues[1].clear_1e4a0();
                for packet in 1..=count {
                    assert_eq!(queues[1].submit_25b40(packet, 1, || fld32(1.0)), Ok(0));
                }
                assert_eq!(queues[1].count_1e470(), count);
                assert_eq!(
                    [0, 128, 129, 257].map(|i| queues[1].entries()[i][0]),
                    expected
                );
                assert!(queues[1].entries().iter().all(|pair| pair[1] == 0x3f800000));
                assert_eq!(queues[0].entries(), [[16, 0x40000000], [17, 0x3f800000]]);
            }
            _ => unreachable!("{line}"),
        }
    }
}

// Allocations in the native oracle fill new memory with 0xcd, including
// cells the DLL has not written to yet.
fn oracle_buffer(bytes: u32) -> Vec<[u32; 2]> {
    vec![[0xcdcdcdcd; 2]; (bytes / 8) as usize]
}

#[test]
fn packet_queue_constructor_retry_growth_and_clear_match_native_dll() {
    let mut allocations = Vec::new();
    let mut queue = SortedPackets::new_1f8b0_with(|bytes| {
        allocations.push(bytes);
        None
    });
    assert_eq!(allocations, [8000]);
    assert!(queue.pairs.is_empty());
    assert_eq!((queue.count_1e470(), queue.capacity), (0, 1000));

    let error = queue
        .insert_26d50_with(0, [7, 8], |bytes| {
            allocations.push(bytes);
            None
        })
        .unwrap_err();
    assert!(error.contains("0x26df9"), "{error}");
    assert_eq!(allocations, [8000, 8000]);
    assert!(queue.pairs.is_empty());
    assert_eq!((queue.count_1e470(), queue.capacity), (0, 1000));

    let count = queue
        .insert_26d50_with(0, [7, 8], |bytes| {
            allocations.push(bytes);
            Some(oracle_buffer(bytes))
        })
        .unwrap();
    assert_eq!(allocations, [8000, 8000, 8000]);
    assert_eq!(count, 1);
    assert_eq!(queue.capacity, 1000);
    assert_eq!(queue.entries(), [[7, 8]]);
    assert_eq!(queue.pairs[1], [0xcdcdcdcd; 2]);

    assert_eq!(
        queue.insert_26d50_with(0, [11, 12], |_| unreachable!()),
        Ok(2)
    );
    assert_eq!(
        queue.insert_26d50_with(1, [21, 22], |_| unreachable!()),
        Ok(3)
    );
    assert_eq!(queue.entries(), [[11, 12], [21, 22], [7, 8]]);
    queue.clear_1e4a0();
    assert_eq!(queue.count_1e470(), 0);
    assert_eq!(queue.capacity, 1000);
    assert_eq!(&queue.pairs[..3], &[[11, 12], [21, 22], [7, 8]]);
    assert_eq!(
        queue.insert_26d50_with(0, [1, 2], |_| unreachable!()),
        Ok(1)
    );
    assert_eq!(&queue.pairs[..3], &[[1, 2], [21, 22], [7, 8]]);

    queue.clear_1e4a0();
    for i in 0..1000 {
        assert_eq!(
            queue.insert_26d50_with(i, [i, !i], |_| unreachable!()),
            Ok(i + 1)
        );
    }
    let previous = queue.pairs.clone();
    let error = queue
        .insert_26d50_with(333, [0x123, 0x456], |bytes| {
            allocations.push(bytes);
            None
        })
        .unwrap_err();
    assert!(error.contains("0x26da5"), "{error}");
    assert_eq!(allocations, [8000, 8000, 8000, 8800]);
    assert_eq!((queue.count_1e470(), queue.capacity), (1000, 1000));
    assert_eq!(queue.pairs, previous);

    let count = queue
        .insert_26d50_with(333, [0x123, 0x456], |bytes| {
            allocations.push(bytes);
            Some(oracle_buffer(bytes))
        })
        .unwrap();
    assert_eq!(allocations, [8000, 8000, 8000, 8800, 8800]);
    assert_eq!(count, 1001);
    assert_eq!(queue.capacity, 1100);
    assert_eq!(queue.pairs.len(), 1100);
    let mut expected = previous;
    expected.insert(333, [0x123, 0x456]);
    assert_eq!(queue.entries(), expected);
    assert!(queue.pairs[1001..]
        .iter()
        .all(|pair| *pair == [0xcdcdcdcd; 2]));
    assert_eq!(queue.pairs[999], [998, !998]);
    assert_eq!(queue.pairs[1000], [999, !999]);

    let entire_buffer = queue.pairs.clone();
    queue.clear_1e4a0();
    queue.clear_1e4a0();
    assert_eq!(queue.count_1e470(), 0);
    assert_eq!(queue.capacity, 1100);
    assert_eq!(queue.pairs, entire_buffer);
}

#[test]
fn packet_queue_accepts_zero_packet_handle_and_allocates_immediately() {
    let mut queue = SortedPackets::new_1f8b0();
    assert_eq!(
        (queue.count_1e470(), queue.capacity, queue.pairs.len()),
        (0, 1000, 1000)
    );
    assert_eq!(queue.submit_25b40(0, 1, || fld32(1.0)), Ok(0));
    assert_eq!(queue.entries(), [[0, 0x3f800000]]);
    assert!(reserve(0xffffffe1).is_none());
}

#[test]
fn packet_queue_autodemo_frame_two_layer_six_inserts_before_equal_key() {
    // GOG Terrain.dll RVA 0x26d50, repeated layer 6 entry on AutoDemo frame 2.
    let pairs = [
        [0x0af983b0, 0x4369b570],
        [0x0af986f8, 0x4369b239],
        [0x0af98554, 0x4369b239],
        [0x0af9820c, 0x4369b0b7],
        [0x0af98068, 0x4368c8d9],
        [0x0af97690, 0x4368c3fb],
        [0x0af97834, 0x4368c1e2],
        [0x0af97ec4, 0x4368bf2d],
        [0x0af97d20, 0x4368bf2d],
        [0x0af97b7c, 0x4368bf2d],
        [0x0af979d8, 0x4368bf2d],
        [0x0af96b14, 0x435c5f6e],
        [0x0af974ec, 0x435c5d4f],
        [0x0af96cb8, 0x435c5bc5],
        [0x0af97348, 0x435c541b],
        [0x0af971a4, 0x435c541b],
        [0x0af97000, 0x435c541b],
        [0x0af96e5c, 0x435c541b],
    ];
    let mut queue = SortedPackets::new_1f8b0();
    for (index, pair) in pairs.into_iter().enumerate() {
        queue.insert_26d50(index as u32, pair).unwrap();
    }
    let packet = [0x0af9889c, 0x4369b239];
    assert_eq!(
        queue.submit_25b40(packet[0], 0x3f800000, || fld32(f32::from_bits(packet[1]))),
        Ok(0)
    );
    let mut expected = pairs.to_vec();
    expected.insert(1, packet);
    assert_eq!(queue.entries(), expected);
}

#[test]
fn packet_queue_autodemo_frame_forty_appends_unordered_final_key() {
    // GOG Terrain.dll RVA 0x26d50, AutoDemo frame 40.
    let mut queue = SortedPackets::new_1f8b0();
    queue.insert_26d50(0, [0x0af96b14, 0xffc00000]).unwrap();
    assert_eq!(
        queue.submit_25b40(0x0af96cb8, 0x3f000000, || fld32(f32::from_bits(0xffc00000))),
        Ok(0)
    );
    assert_eq!(
        queue.entries(),
        [[0x0af96b14, 0xffc00000], [0x0af96cb8, 0xffc00000]]
    );
}
