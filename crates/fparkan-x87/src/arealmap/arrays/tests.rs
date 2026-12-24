use super::*;
use std::sync::Arc;

const BASE: u32 = 0x3a870000;
const D: u32 = BASE + 0x1020;
const N: u32 = BASE + 0x3020;
const X: u32 = BASE + 0x5000;
const E: u32 = BASE + 0x7000;
const SEED: u32 = 0x87000000;

fn seeded(address: u32, words: u32) -> impl Iterator<Item = u32> {
    let offset = address - BASE;
    (0..words).map(move |index| SEED + offset + index * 4)
}

fn block_words(heap: &Heap, address: u32, words: usize) -> &[u32] {
    &heap.blocks[&BASE][((address - BASE) / 4) as usize..][..words]
}

fn check_vector(row: &str) {
    let mut fields = row.split_ascii_whitespace();
    let kind = fields.next().unwrap();
    let values: Vec<_> = fields
        .map(|word| u32::from_str_radix(word, 16).unwrap())
        .collect();
    let mut heap = Heap::default();
    heap.blocks.insert(BASE, seeded(BASE, 0x8000 / 4).collect());
    heap.map_module(0x1003d23c, Arc::from(&b"MAttay<T>::Insert()\0"[..]));
    heap.map_module(0x1003d2a8, Arc::from(&b"InsertToArray() Fail...\n\0"[..]));

    let (actual, mut expected, patches) = match kind {
        "C" => {
            let &[code, len, address, eax, ref patches @ ..] = values.as_slice() else {
                panic!("invalid exception vector {row}");
            };
            if address == X {
                for index in 0..300u32 {
                    heap.set_byte(X + index, (index % 255 + 1) as u8, 0);
                }
                heap.set_byte(X + len, 0, 0);
            }
            assert_eq!(exception_2c950(&mut heap, E, code, address), eax, "{row}");
            let mut expected = vec![0; 68];
            expected[0] = 0x87006ffc;
            expected[67] = 0x87007108;
            (block_words(&heap, E - 4, 68).to_vec(), expected, patches)
        }
        "A" => {
            let &[rva, size, cap, step, data, src, count, pos, loss, eax, allocs, rounded, frees, freed, thrown, ref patches @ ..] =
                values.as_slice()
            else {
                panic!("invalid array vector {row}");
            };
            let vtable = if rva == 0x63a0 {
                0x10039360
            } else {
                0x10039224
            };
            let descriptor = [vtable, size, cap, data, step, 0x87000014];
            heap.blocks.get_mut(&BASE).unwrap()[..6].copy_from_slice(&descriptor);
            let mut calls = (Vec::new(), Vec::new());
            let mut allocate = |calls: &mut (Vec<u32>, Vec<u32>), _: &mut Heap, bytes, site| {
                assert!(matches!(site, 0x3c57 | 0x6486), "{row}");
                calls.0.push(u32::max(1, bytes).wrapping_add(15) & !15);
                if calls.0.len() as u32 == loss {
                    0
                } else {
                    N
                }
            };
            let mut delete = |calls: &mut (Vec<u32>, Vec<u32>), _: &mut Heap, addr, site| {
                assert!(matches!(site, 0x3d57 | 0x6526), "{row}");
                assert_ne!(addr, 0, "{row}");
                calls.1.push(addr);
                0x774488dd
            };
            let result = match rva {
                0x3c00 => grow_nodes_3c00(
                    &mut heap,
                    BASE + 0xc,
                    size,
                    src,
                    count,
                    pos,
                    step,
                    E,
                    &mut calls,
                    &mut allocate,
                    &mut delete,
                ),
                0x37e0 => insert_nodes_37e0(
                    &mut heap,
                    BASE,
                    src,
                    count,
                    pos,
                    E,
                    &mut calls,
                    &mut allocate,
                    &mut delete,
                ),
                0x63a0 => insert_ids_63a0(
                    &mut heap,
                    BASE,
                    src,
                    count,
                    pos,
                    E,
                    &mut calls,
                    &mut allocate,
                    &mut delete,
                ),
                _ => panic!("unknown array RVA {rva:#x}"),
            };
            let (returned, exception, did_throw) = match result {
                Ok(eax) => (eax, [0; 6], 0),
                Err(record) => (0xfceccccc, record, 1),
            };
            assert_eq!((returned, did_throw), (eax, thrown), "{row}");
            assert_eq!(
                (calls.0.len(), calls.0.first().copied().unwrap_or(0)),
                (allocs as usize, rounded),
                "{row}"
            );
            assert_eq!(
                (calls.1.len(), calls.1.first().copied().unwrap_or(0)),
                (frees as usize, freed),
                "{row}"
            );

            let mut actual = Vec::with_capacity(226);
            actual.extend_from_slice(block_words(&heap, BASE, 6));
            actual.extend_from_slice(block_words(&heap, D - 0x10, 44));
            actual.extend_from_slice(block_words(&heap, N - 0x10, 104));
            actual.extend(exception);
            actual.extend_from_slice(block_words(&heap, E, 66));

            let mut expected = Vec::with_capacity(226);
            expected.extend(descriptor);
            expected.extend(seeded(D - 0x10, 44));
            expected.extend(seeded(N - 0x10, 104));
            expected.extend([0; 6]);
            if thrown == 0 {
                expected.extend(seeded(E, 66));
            } else {
                expected.extend([0; 66]);
            }
            (actual, expected, patches)
        }
        _ => panic!("unknown vector type {kind}"),
    };

    assert_eq!(patches.len() % 2, 0, "{row}");
    for patch in patches.chunks_exact(2) {
        expected[patch[0] as usize] = patch[1];
    }
    assert_eq!(actual.len(), expected.len(), "{row}");
    for (index, (&got, &want)) in actual.iter().zip(&expected).enumerate() {
        assert_eq!(
            got, want,
            "{row}\nword {index:#x}: actual {got:#010x}, expected {want:#010x}"
        );
    }
}

#[test]
fn areal_arrays_match_original() {
    // ArealMap.dll 0x2c950, 0x3c00, 0x37e0 and 0x63a0 in s7m29-packed.log.
    for row in r#"C 0 0 3a875000 3a877000 1 10039be0 42 87000000
C 306090c 3 3a875000 3a877000 1 10039be0 2 306090c 3 30201 42 87000000
C 11223344 11 3a875000 3a877000 1 10039be0 2 11223344 3 4030201 4 8070605 5 c0b0a09 6 100f0e0d 7 11 42 87000000
C fffefdf8 fe 3a875000 3a877000 1 10039be0 2 fffefdf8 3 4030201 4 8070605 5 c0b0a09 6 100f0e0d 7 14131211 8 18171615 9 1c1b1a19 a 201f1e1d b 24232221 c 28272625 d 2c2b2a29 e 302f2e2d f 34333231 10 38373635 11 3c3b3a39 12 403f3e3d 13 44434241 14 48474645 15 4c4b4a49 16 504f4e4d 17 54535251 18 58575655 19 5c5b5a59 1a 605f5e5d 1b 64636261 1c 68676665 1d 6c6b6a69 1e 706f6e6d 1f 74737271 20 78777675 21 7c7b7a79 22 807f7e7d 23 84838281 24 88878685 25 8c8b8a89 26 908f8e8d 27 94939291 28 98979695 29 9c9b9a99 2a a09f9e9d 2b a4a3a2a1 2c a8a7a6a5 2d acabaaa9 2e b0afaead 2f b4b3b2b1 30 b8b7b6b5 31 bcbbbab9 32 c0bfbebd 33 c4c3c2c1 34 c8c7c6c5 35 cccbcac9 36 d0cfcecd 37 d4d3d2d1 38 d8d7d6d5 39 dcdbdad9 3a e0dfdedd 3b e4e3e2e1 3c e8e7e6e5 3d ecebeae9 3e f0efeeed 3f f4f3f2f1 40 f8f7f6f5 41 fcfbfaf9 42 8700fefd
C 10100fc ff 3a875000 3a877000 1 10039be0 2 10100fc 3 4030201 4 8070605 5 c0b0a09 6 100f0e0d 7 14131211 8 18171615 9 1c1b1a19 a 201f1e1d b 24232221 c 28272625 d 2c2b2a29 e 302f2e2d f 34333231 10 38373635 11 3c3b3a39 12 403f3e3d 13 44434241 14 48474645 15 4c4b4a49 16 504f4e4d 17 54535251 18 58575655 19 5c5b5a59 1a 605f5e5d 1b 64636261 1c 68676665 1d 6c6b6a69 1e 706f6e6d 1f 74737271 20 78777675 21 7c7b7a79 22 807f7e7d 23 84838281 24 88878685 25 8c8b8a89 26 908f8e8d 27 94939291 28 98979695 29 9c9b9a99 2a a09f9e9d 2b a4a3a2a1 2c a8a7a6a5 2d acabaaa9 2e b0afaead 2f b4b3b2b1 30 b8b7b6b5 31 bcbbbab9 32 c0bfbebd 33 c4c3c2c1 34 c8c7c6c5 35 cccbcac9 36 d0cfcecd 37 d4d3d2d1 38 d8d7d6d5 39 dcdbdad9 3a e0dfdedd 3b e4e3e2e1 3c e8e7e6e5 3d ecebeae9 3e f0efeeed 3f f4f3f2f1 40 f8f7f6f5 41 fcfbfaf9 42 87fffefd
C 24476a88 122 3a875000 3a877000 1 10039be0 2 24476a88 3 4030201 4 8070605 5 c0b0a09 6 100f0e0d 7 14131211 8 18171615 9 1c1b1a19 a 201f1e1d b 24232221 c 28272625 d 2c2b2a29 e 302f2e2d f 34333231 10 38373635 11 3c3b3a39 12 403f3e3d 13 44434241 14 48474645 15 4c4b4a49 16 504f4e4d 17 54535251 18 58575655 19 5c5b5a59 1a 605f5e5d 1b 64636261 1c 68676665 1d 6c6b6a69 1e 706f6e6d 1f 74737271 20 78777675 21 7c7b7a79 22 807f7e7d 23 84838281 24 88878685 25 8c8b8a89 26 908f8e8d 27 94939291 28 98979695 29 9c9b9a99 2a a09f9e9d 2b a4a3a2a1 2c a8a7a6a5 2d acabaaa9 2e b0afaead 2f b4b3b2b1 30 b8b7b6b5 31 bcbbbab9 32 c0bfbebd 33 c4c3c2c1 34 c8c7c6c5 35 cccbcac9 36 d0cfcecd 37 d4d3d2d1 38 d8d7d6d5 39 dcdbdad9 3a e0dfdedd 3b e4e3e2e1 3c e8e7e6e5 3d ecebeae9 3e f0efeeed 3f f4f3f2f1 40 f8f7f6f5 41 fcfbfaf9 42 87fffefd
C ffffffff 0 0 3a877000 1 10039be0 2 ffffffff 42 87000000
C 8 0 3a877008 3a877000 1 10039be0 2 8 42 87000000
C 1010101 0 3a877004 3a877000 1 10039be0 2 1010101 3 1010101 4 1010101 5 1010101 6 1010101 7 1010101 8 1010101 9 1010101 a 1010101 b 1010101 c 1010101 d 1010101 e 1010101 f 1010101 10 1010101 11 1010101 12 1010101 13 1010101 14 1010101 15 1010101 16 1010101 17 1010101 18 1010101 19 1010101 1a 1010101 1b 1010101 1c 1010101 1d 1010101 1e 1010101 1f 1010101 20 1010101 21 1010101 22 1010101 23 1010101 24 1010101 25 1010101 26 1010101 27 1010101 28 1010101 29 1010101 2a 1010101 2b 1010101 2c 1010101 2d 1010101 2e 1010101 2f 1010101 30 1010101 31 1010101 32 1010101 33 1010101 34 1010101 35 1010101 36 1010101 37 1010101 38 1010101 39 1010101 3a 1010101 3b 1010101 3c 1010101 3d 1010101 3e 1010101 3f 1010101 40 1010101 41 1010101 42 87010101
A 37e0 3 0 3 3a871020 0 0 0 0 3 0 0 0 0 0 2 6
A 37e0 3 0 3 3a871020 0 1 0 0 4 1 70 1 3a871020 0 1 4 2 7 3 3a873020 36 1 37 ffffffff 38 ffffffff 39 ffffffff 3a 87001020 3b 87001024 3c 87001028 3d 8700102c 3e 87001030 3f 87001034 40 87001038 41 8700103c 42 87001040 43 87001044 44 87001048 45 8700104c 46 1 47 ffffffff 48 ffffffff 49 ffffffff 4a 1 4b ffffffff 4c ffffffff 4d ffffffff 4e 1 4f ffffffff 50 ffffffff 51 ffffffff
A 37e0 3 0 3 3a871020 3a875000 2 0 0 5 1 80 1 3a871020 0 1 5 2 8 3 3a873020 36 87005000 37 87005004 38 87005008 39 8700500c 3a 87005010 3b 87005014 3c 87005018 3d 8700501c 3e 87001020 3f 87001024 40 87001028 41 8700102c 42 87001030 43 87001034 44 87001038 45 8700103c 46 87001040 47 87001044 48 87001048 49 8700104c 4a 1 4b ffffffff 4c ffffffff 4d ffffffff 4e 1 4f ffffffff 50 ffffffff 51 ffffffff 52 1 53 ffffffff 54 ffffffff 55 ffffffff
A 37e0 3 0 3 3a871020 3a875000 ffffffff 0 0 2 0 0 0 0 0 1 2 2 5
A 37e0 3 0 3 3a871020 3a871050 1 4 0 fceccccc 0 0 0 0 1 9a e06d7363 9b 1 9c 3 9d 19930520 9e 3a877000 9f 1003a53c a0 10039be0 a1 3 a2 7474414d a3 543c7961 a4 493a3a3e a5 7265736e a6 292874 e1 87000000
A 37e0 3 0 3 3a871020 0 ffffffff ffffffff 0 2 0 0 0 0 0 1 2 2 5
A 37e0 3 4 3 3a871020 3a875000 0 0 0 0 0 0 0 0 0
A 37e0 3 4 3 3a871020 0 1 0 0 0 0 0 0 0 0 1 4 e 87001020 f 87001024 10 87001028 11 8700102c 12 87001030 13 87001034 14 87001038 15 8700103c 16 87001040 17 87001044 18 87001048 19 8700104c
A 37e0 3 4 3 3a871020 3a871020 1 0 0 3a871020 0 0 0 0 0 1 4 e 87001020 f 87001024 10 87001028 11 8700102c 12 87001030 13 87001034 14 87001038 15 8700103c 16 87001040 17 87001044 18 87001048 19 8700104c
A 37e0 3 4 3 3a871020 0 2 1 0 5 1 80 1 3a871020 0 1 5 2 8 3 3a873020 36 87001020 37 87001024 38 87001028 39 8700102c 3a 1 3b ffffffff 3c ffffffff 3d ffffffff 3e 1 3f ffffffff 40 ffffffff 41 ffffffff 42 87001030 43 87001034 44 87001038 45 8700103c 46 87001040 47 87001044 48 87001048 49 8700104c 4a 1 4b ffffffff 4c ffffffff 4d ffffffff 4e 1 4f ffffffff 50 ffffffff 51 ffffffff 52 1 53 ffffffff 54 ffffffff 55 ffffffff
A 37e0 3 4 3 3a871020 3a871050 1 3 0 3a871020 0 0 0 0 0 1 4
A 37e0 3 4 3 3a871020 0 0 4 0 fceccccc 0 0 0 0 1 9a e06d7363 9b 1 9c 3 9d 19930520 9e 3a877000 9f 1003a53c a0 10039be0 a1 3 a2 7474414d a3 543c7961 a4 493a3a3e a5 7265736e a6 292874 e1 87000000
A 37e0 3 5 3 3a871020 3a871020 0 1 0 0 0 0 0 0 0
A 37e0 3 5 3 3a871020 3a871050 1 1 0 3a871020 0 0 0 0 0 1 4 e 87001040 f 87001044 10 87001048 11 8700104c 12 87001030 13 87001034 14 87001038 15 8700103c 16 87001040 17 87001044 18 87001048 19 8700104c
A 37e0 3 5 3 3a871020 3a871030 1 3 0 3a871020 0 0 0 0 0 1 4 16 87001030 17 87001034 18 87001038 19 8700103c
A 37e0 3 5 3 3a871020 0 ffffffff 3 0 2 0 0 0 0 0 1 2
A 37e0 3 5 3 3a871020 3a875000 0 ffffffff 0 2 0 0 0 0 0
A 37e0 3 5 3 3a871020 0 2 80000000 0 2 0 0 0 0 0 1 5
A 37e0 0 0 10 0 0 1 ffffffff 0 1 1 110 0 0 0 1 1 2 11 3 3a873020 36 1 37 ffffffff 38 ffffffff 39 ffffffff 3a 1 3b ffffffff 3c ffffffff 3d ffffffff 3e 1 3f ffffffff 40 ffffffff 41 ffffffff 42 1 43 ffffffff 44 ffffffff 45 ffffffff 46 1 47 ffffffff 48 ffffffff 49 ffffffff 4a 1 4b ffffffff 4c ffffffff 4d ffffffff 4e 1 4f ffffffff 50 ffffffff 51 ffffffff 52 1 53 ffffffff 54 ffffffff 55 ffffffff 56 1 57 ffffffff 58 ffffffff 59 ffffffff 5a 1 5b ffffffff 5c ffffffff 5d ffffffff 5e 1 5f ffffffff 60 ffffffff 61 ffffffff 62 1 63 ffffffff 64 ffffffff 65 ffffffff 66 1 67 ffffffff 68 ffffffff 69 ffffffff 6a 1 6b ffffffff 6c ffffffff 6d ffffffff 6e 1 6f ffffffff 70 ffffffff 71 ffffffff 72 1 73 ffffffff 74 ffffffff 75 ffffffff 76 1 77 ffffffff 78 ffffffff 79 ffffffff
A 37e0 1 1 10 3a871020 0 1 0 1 fceccccc 1 120 0 0 1 9a e06d7363 9b 1 9c 3 9d 19930520 9e 3a877000 9f 1003a53c a0 10039be0 a1 8 a2 65736e49 a3 6f547472 a4 61727241 a5 20292879 a6 6c696146 a7 a2e2e2e e1 87000000
A 37e0 ffffffff ffffffff 2 3a871020 3a875000 2 ffffffff 0 fceccccc 0 0 0 0 1 9a e06d7363 9b 1 9c 3 9d 19930520 9e 3a877000 9f 1003a53c a0 10039be0 a1 3 a2 65736e49 a3 6f547472 a4 61727241 a5 20292879 a6 6c696146 a7 a2e2e2e e1 87000000
A 37e0 3 4 1 3a871020 3a87101f 1 1 0 3a871020 0 0 0 0 0 1 4 e 102087 f 102487 10 102887 11 102c87 12 87001030 13 87001034 14 87001038 15 8700103c 16 87001040 17 87001044 18 87001048 19 8700104c
A 63a0 3 0 3 3a871020 0 0 0 0 3 0 0 0 0 0 2 6
A 63a0 3 0 3 3a871020 0 1 0 0 4 1 20 1 3a871020 0 1 4 2 7 3 3a873020 37 87001020 38 87001024 39 87001028
A 63a0 3 0 3 3a871020 3a875000 2 0 0 5 1 20 1 3a871020 0 1 5 2 8 3 3a873020 36 87005000 37 87005004 38 87001020 39 87001024 3a 87001028
A 63a0 3 0 3 3a871020 3a875000 ffffffff 0 0 2 0 0 0 0 0 1 2 2 5
A 63a0 3 0 3 3a871020 3a87102c 1 4 0 fceccccc 0 0 0 0 1 9a e06d7363 9b 1 9c 3 9d 19930520 9e 3a877000 9f 1003a53c a0 10039be0 a1 3 a2 7474414d a3 543c7961 a4 493a3a3e a5 7265736e a6 292874 e1 87000000
A 63a0 3 0 3 3a871020 0 ffffffff ffffffff 0 2 0 0 0 0 0 1 2 2 5
A 63a0 3 4 3 3a871020 3a875000 0 0 0 0 0 0 0 0 0
A 63a0 3 4 3 3a871020 0 1 0 0 0 0 0 0 0 0 1 4 b 87001020 c 87001024 d 87001028
A 63a0 3 4 3 3a871020 3a871020 1 0 0 3a871020 0 0 0 0 0 1 4 b 87001020 c 87001024 d 87001028
A 63a0 3 4 3 3a871020 0 2 1 0 5 1 20 1 3a871020 0 1 5 2 8 3 3a873020 36 87001020 39 87001024 3a 87001028
A 63a0 3 4 3 3a871020 3a87102c 1 3 0 3a871020 0 0 0 0 0 1 4
A 63a0 3 4 3 3a871020 0 0 4 0 fceccccc 0 0 0 0 1 9a e06d7363 9b 1 9c 3 9d 19930520 9e 3a877000 9f 1003a53c a0 10039be0 a1 3 a2 7474414d a3 543c7961 a4 493a3a3e a5 7265736e a6 292874 e1 87000000
A 63a0 3 5 3 3a871020 3a871020 0 1 0 0 0 0 0 0 0
A 63a0 3 5 3 3a871020 3a87102c 1 1 0 3a871020 0 0 0 0 0 1 4 b 87001028 c 87001024 d 87001028
A 63a0 3 5 3 3a871020 3a871024 1 3 0 3a871020 0 0 0 0 0 1 4 d 87001024
A 63a0 3 5 3 3a871020 0 ffffffff 3 0 2 0 0 0 0 0 1 2
A 63a0 3 5 3 3a871020 3a875000 0 ffffffff 0 2 0 0 0 0 0
A 63a0 3 5 3 3a871020 0 2 80000000 0 2 0 0 0 0 0 1 5
A 63a0 0 0 10 0 0 1 ffffffff 0 1 1 50 0 0 0 1 1 2 11 3 3a873020
A 63a0 1 1 10 3a871020 0 1 0 1 fceccccc 1 50 0 0 1 9a e06d7363 9b 1 9c 3 9d 19930520 9e 3a877000 9f 1003a53c a0 10039be0 a1 8 a2 65736e49 a3 6f547472 a4 61727241 a5 20292879 a6 6c696146 a7 a2e2e2e e1 87000000
A 63a0 ffffffff ffffffff 2 3a871020 3a875000 2 ffffffff 0 fceccccc 0 0 0 0 1 9a e06d7363 9b 1 9c 3 9d 19930520 9e 3a877000 9f 1003a53c a0 10039be0 a1 3 a2 65736e49 a3 6f547472 a4 61727241 a5 20292879 a6 6c696146 a7 a2e2e2e e1 87000000
A 63a0 3 4 1 3a871020 3a87101f 1 1 0 3a871020 0 0 0 0 0 1 4 b 102087 c 87001024 d 87001028
A 3c00 3 0 3 3a871020 0 0 0 0 0 0 0 0 0 0
A 3c00 3 0 3 3a871020 3a871020 1 0 0 774488dd 1 70 1 3a871020 0 3 3a873020 36 87001020 37 87001024 38 87001028 39 8700102c 3a 87001020 3b 87001024 3c 87001028 3d 8700102c 3e 87001030 3f 87001034 40 87001038 41 8700103c 42 87001040 43 87001044 44 87001048 45 8700104c 46 1 47 ffffffff 48 ffffffff 49 ffffffff 4a 1 4b ffffffff 4c ffffffff 4d ffffffff 4e 1 4f ffffffff 50 ffffffff 51 ffffffff
A 3c00 3 0 3 3a871020 3a871020 0 1 0 0 0 0 0 0 0
A 3c00 3 0 3 3a871020 3a875000 0 3 0 0 0 0 0 0 0
A 3c00 3 0 3 3a871020 0 0 4 0 fceccccc 0 0 0 0 1 9a e06d7363 9b 1 9c 3 9d 19930520 9e 3a877000 9f 1003a53c a0 10039be0 a1 3 a2 65736e49 a3 6f547472 a4 61727241 a5 20292879 a6 6c696146 a7 a2e2e2e e1 87000000
A 3c00 3 0 3 3a871020 3a871020 0 ffffffff 0 0 0 0 0 0 0
A 3c00 3 0 3 3a871020 3a871050 ffffffff 80000000 0 ffffffff 0 0 0 0 0
A 3c00 0 0 10 0 0 1 ffffffff 0 0 1 110 0 0 0 3 3a873020 36 1 37 ffffffff 38 ffffffff 39 ffffffff 3a 1 3b ffffffff 3c ffffffff 3d ffffffff 3e 1 3f ffffffff 40 ffffffff 41 ffffffff 42 1 43 ffffffff 44 ffffffff 45 ffffffff 46 1 47 ffffffff 48 ffffffff 49 ffffffff 4a 1 4b ffffffff 4c ffffffff 4d ffffffff 4e 1 4f ffffffff 50 ffffffff 51 ffffffff 52 1 53 ffffffff 54 ffffffff 55 ffffffff 56 1 57 ffffffff 58 ffffffff 59 ffffffff 5a 1 5b ffffffff 5c ffffffff 5d ffffffff 5e 1 5f ffffffff 60 ffffffff 61 ffffffff 62 1 63 ffffffff 64 ffffffff 65 ffffffff 66 1 67 ffffffff 68 ffffffff 69 ffffffff 6a 1 6b ffffffff 6c ffffffff 6d ffffffff 6e 1 6f ffffffff 70 ffffffff 71 ffffffff 72 1 73 ffffffff 74 ffffffff 75 ffffffff 76 1 77 ffffffff 78 ffffffff 79 ffffffff
A 3c00 1 1 10 3a871020 0 1 0 1 fceccccc 1 120 0 0 1 9a e06d7363 9b 1 9c 3 9d 19930520 9e 3a877000 9f 1003a53c a0 10039be0 a1 8 a2 65736e49 a3 6f547472 a4 61727241 a5 20292879 a6 6c696146 a7 a2e2e2e e1 87000000
A 3c00 ffffffff ffffffff 2 3a871020 3a875000 2 ffffffff 0 fceccccc 0 0 0 0 1 9a e06d7363 9b 1 9c 3 9d 19930520 9e 3a877000 9f 1003a53c a0 10039be0 a1 3 a2 65736e49 a3 6f547472 a4 61727241 a5 20292879 a6 6c696146 a7 a2e2e2e e1 87000000
A 3c00 3 4 1 3a871020 3a87101f 1 1 0 774488dd 1 50 1 3a871020 0 3 3a873020 36 87001020 37 87001024 38 87001028 39 8700102c 3a 102087 3b 102487 3c 102887 3d 102c87 3e 87001030 3f 87001034 40 87001038 41 8700103c 42 87001040 43 87001044 44 87001048 45 8700104c 46 1 47 ffffffff 48 ffffffff 49 ffffffff
A 37e0 0 0 ffffffff 0 0 1 0 0 1 1 10 0 0 0 1 1 3 3a873020
A 37e0 0 0 ffffffff 0 3a875000 1 0 0 1 1 10 0 0 0 1 1 3 3a873020 36 87005000 37 87005004 38 87005008 39 8700500c
A 37e0 2 80000000 80000000 3a871020 3a875000 7fffffff 1 0 80000001 1 10 1 3a871020 0 1 80000001 2 1 3 3a873020 36 87001030 37 87001034 38 87001038 39 8700103c
A 63a0 0 0 ffffffff 0 0 1 0 0 1 1 10 0 0 0 1 1 3 3a873020
A 63a0 0 0 ffffffff 0 3a875000 1 0 0 1 1 10 0 0 0 1 1 3 3a873020 36 87005000
A 63a0 2 80000000 80000000 3a871020 3a875000 7fffffff 1 0 80000001 1 10 1 3a871020 0 1 80000001 2 1 3 3a873020 36 87001024
A 3c00 0 0 ffffffff 0 0 1 0 0 0 1 10 0 0 0 3 3a873020
A 3c00 0 0 ffffffff 0 3a875000 1 0 0 0 1 10 0 0 0 3 3a873020 36 87005000 37 87005004 38 87005008 39 8700500c
A 3c00 2 80000000 80000000 3a871020 3a875000 7fffffff 1 0 774488dd 1 10 1 3a871020 0 3 3a873020 36 87001030 37 87001034 38 87001038 39 8700103c
A 37e0 3 10000003 4 3a871020 3a875000 10000000 3 0 3a871020 0 0 0 0 0 1 10000003
A 3c00 0 0 f0000001 0 3a875000 10000000 0 0 0 1 10 0 0 0 3 3a873020 36 1 37 ffffffff 38 ffffffff 39 ffffffff
A 37e0 0 0 f0000001 0 3a875000 10000000 0 0 10000000 1 10 0 0 0 1 10000000 2 1 3 3a873020 36 1 37 ffffffff 38 ffffffff 39 ffffffff"#.lines() {
        check_vector(row);
    }
}

#[test]
#[ignore = "requires native ArealMap.dll vectors"]
fn areal_arrays_match_original_full() {
    let path = std::env::var_os("FPARKAN_S7M29_ARRAY")
        .expect("set FPARKAN_S7M29_ARRAY to s7m29-packed.log");
    let text = std::fs::read_to_string(path).unwrap();
    let mut rows = text.lines();
    for _ in 0..2337 {
        check_vector(rows.next().unwrap());
    }
    assert_eq!(rows.next(), Some("OK 2337"));
    assert_eq!(rows.next(), None);
}
