use super::*;

const Q: u32 = 0x3c470000;
const S: u32 = Q + 0x100;
const O: u32 = Q + 0x200;
const F: u32 = Q + 0x300;
const H: u32 = Q + 0x400;
const A: u32 = Q + 0x500;
const Z: u32 = Q + 0x600;
const ID_WORD: usize = (0x158388 - 0x1554a8) / 4;
const INTERFACE_WORD: usize = (0x15e148 - 0x1554a8) / 4;

struct Buffers {
    groups: Vec<u32>,
    classes: Vec<u32>,
    reserved: [u8; 3000],
    expected_groups: Vec<u32>,
    expected_classes: Vec<u32>,
}

impl Buffers {
    fn new() -> Self {
        Self {
            groups: vec![0; 8 * GROUP_WORDS],
            classes: vec![0; 18 * 3001],
            reserved: [0; 3000],
            expected_groups: vec![0; 8 * GROUP_WORDS],
            expected_classes: vec![0; 18 * 3001],
        }
    }

    fn reset(&mut self) {
        self.groups.fill(0);
        self.classes.fill(0);
        self.reserved.fill(0);
    }
}

struct Callbacks {
    player: u32,
    kind: u32,
    ids: [u32; 2],
    id_queries: usize,
    assigned: u32,
    old_kind: u32,
    property_bits: u32,
    mode: u32,
    trace: Vec<u32>,
}

impl Callbacks {
    fn object_id(&mut self, obj: u32) -> u32 {
        assert_eq!(obj, S);
        let result = self.ids[self.id_queries];
        self.id_queries += 1;
        self.trace.extend([0x24, obj, result]);
        result
    }

    fn kind(&mut self, obj: u32) -> u32 {
        let result = match obj {
            S => self.kind,
            O => self.old_kind,
            _ => panic!("unexpected kind recipient {obj:#x}"),
        };
        self.trace.extend([0x2c, obj, result]);
        result
    }

    fn set_id(&mut self, obj: u32, id: u32) -> u32 {
        assert_eq!(obj, S);
        self.assigned = id;
        self.trace.extend([0x28, obj, id]);
        obj
    }

    fn query(&mut self, obj: u32, id: u32, out: &mut u32) -> u32 {
        let result = match obj {
            O => {
                assert_eq!((id, *out), (0x16, self.old_kind));
                *out = F;
                u32::from(self.mode & 4 == 0)
            }
            S => {
                assert_eq!((id, *out), (0x18, S));
                if self.mode & 2 == 0 {
                    *out = H;
                }
                if self.mode & 1 == 0 {
                    0x80000000
                } else {
                    0
                }
            }
            A => {
                assert_eq!(id, 0x302);
                *out = Z;
                if self.mode & 2 == 0 {
                    0xfffffffe
                } else {
                    0
                }
            }
            _ => panic!("unexpected query recipient {obj:#x}"),
        };
        self.trace.extend([id, obj, result, *out]);
        result
    }

    fn property(&mut self, obj: u32, key: u32, out: &mut u32) -> u32 {
        assert_eq!((obj, key), (F, 0x31));
        *out = Q + 0x5a0;
        self.trace
            .extend([0x14, obj, key, *out, self.property_bits]);
        0
    }

    fn read_word(&mut self, address: u32) -> u32 {
        assert_eq!(address, Q + 0x5a0);
        self.property_bits
    }

    fn format(&mut self, dest: u32, fmt: u32, args: &[u32]) -> u32 {
        self.trace.extend([0x1708e, dest, fmt]);
        self.trace.extend_from_slice(args);
        0
    }

    fn error(&mut self, msg: u32, arg: u32) -> u32 {
        self.trace.extend([0x28e0, msg, arg]);
        0
    }

    fn delete(
        &mut self,
        _groups: &mut [u32],
        _classes: &mut [u32],
        _count: &mut u32,
        obj: u32,
        flag: u32,
    ) -> u32 {
        assert_eq!((obj, flag), (O, 1));
        self.trace.extend([0x87e0, obj, flag]);
        0
    }

    fn landscape(&mut self, queue: u32) -> u32 {
        assert_eq!(queue, Q);
        let result = if self.mode & 1 != 0 { 0 } else { A };
        self.trace.extend([0x30, queue, result]);
        result
    }

    fn remove(&mut self, groups: &mut [u32], obj: u32, scene: u32) -> u32 {
        assert_eq!((obj, scene), (Z, S));
        self.trace.extend([0x10, obj, scene]);
        let player = self.player as usize * GROUP_WORDS;
        match self.mode {
            8 => groups[player + (self.ids[0] & 0xffff) as usize] = O,
            12 => groups[player + LIMIT_WORD] = 13,
            _ => {}
        }
        7
    }
}

fn parse(row: &str, kind: &str) -> Vec<u32> {
    let mut fields = row.split_ascii_whitespace();
    assert_eq!(fields.next(), Some(kind));
    fields
        .map(|word| u32::from_str_radix(word, 16).unwrap())
        .collect()
}

fn check_words(actual: &[u32], expected: &[u32], table: &str, row: &str, index: usize) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "{table}, vector {index}: {row}"
    );
    if actual != expected {
        let (word, (&got, &want)) = actual
            .iter()
            .zip(expected)
            .enumerate()
            .find(|(_, (a, b))| a != b)
            .unwrap();
        panic!("{table}[{word:#x}] actual {got:08x}, expected {want:08x}, vector {index}: {row}");
    }
}

fn check_packed(buffers: &mut Buffers, row: &str, index: usize) {
    let values = parse(row, "R");
    let &[op, player, kind, id0, id1, flags, names, lo, hi, ms, camera_flag, old_kind, property_bits, mode, initial_count, full, before_words, ref tail @ ..] =
        values.as_slice()
    else {
        panic!("invalid inputs, vector {index}: {row}");
    };
    let (before, tail) = tail.split_at(before_words as usize * 2);
    let &[eax, final_count, assigned, trace_len, ref tail @ ..] = tail else {
        panic!("missing output, vector {index}: {row}");
    };
    let (trace, tail) = tail.split_at(trace_len as usize);
    let (&group_words, tail) = tail.split_first().unwrap();
    let (group_changes, tail) = tail.split_at(group_words as usize * 2);
    let (&class_words, class_changes) = tail.split_first().unwrap();
    assert_eq!(
        class_changes.len(),
        class_words as usize * 2,
        "vector {index}: {row}"
    );

    buffers.reset();
    let Buffers {
        groups,
        classes,
        reserved,
        expected_groups,
        expected_classes,
    } = buffers;
    for pair in before.chunks_exact(2) {
        let (address, value) = (pair[0], pair[1]);
        if address >= 0x1554a8 {
            groups[((address - 0x1554a8) / 4) as usize] = value;
        } else if address >= 0x1328b0 {
            let byte = (address - 0x1328b0) as usize;
            reserved[byte..byte + 4].copy_from_slice(&value.to_le_bytes());
        } else {
            classes[((address - 0x3a758) / 4) as usize] = value;
        }
    }
    let group = (player & 7) as usize * GROUP_WORDS;
    for i in 0..full {
        groups[group + i as usize] = 0x50401000 + i * 4;
    }
    expected_groups.copy_from_slice(groups);
    expected_classes.copy_from_slice(classes);
    for pair in group_changes.chunks_exact(2) {
        expected_groups[pair[0] as usize] = pair[1];
    }
    for pair in class_changes.chunks_exact(2) {
        expected_classes[pair[0] as usize] = pair[1];
    }

    let mut ctx = Callbacks {
        player,
        kind,
        ids: [id0, id1],
        id_queries: 0,
        assigned: 0,
        old_kind,
        property_bits,
        mode,
        trace: Vec::new(),
    };
    let mut count = initial_count;
    let ret = match op {
        0x55f0 => {
            let long1 = std::array::from_fn::<_, 159, _>(|i| 0x81 + ((i * 17) % 119) as u8);
            let long2 = std::array::from_fn::<_, 159, _>(|i| 0x21 + (i % 91) as u8);
            let names1 = [None, Some(&b"unit"[..]), Some(&[][..]), Some(&long1[..])];
            let names2 = [None, Some(&b"AutoMAP"[..]), Some(&[][..]), Some(&long2[..])];
            register_object_55f0(
                groups,
                classes,
                &mut count,
                (u64::from(hi) << 32) | u64::from(lo),
                camera_flag as u8,
                reserved,
                S,
                player,
                names1[((names >> 2) & 3) as usize],
                names2[(names & 3) as usize],
                flags,
                &mut ctx,
                Callbacks::object_id,
                Callbacks::kind,
                Callbacks::set_id,
                Callbacks::query,
                Callbacks::property,
                Callbacks::read_word,
                Callbacks::format,
                Callbacks::error,
                Callbacks::delete,
            )
        }
        0x5ea0 => unregister_object_5ea0(
            groups,
            classes,
            &mut count,
            ms,
            Q,
            S,
            &mut ctx,
            Callbacks::object_id,
            Callbacks::landscape,
            Callbacks::query,
            Callbacks::remove,
            Callbacks::format,
            Callbacks::error,
        ),
        _ => panic!("unknown operation {op:#x}, vector {index}: {row}"),
    };
    assert_eq!(
        (ret, count, ctx.assigned),
        (eax, final_count, assigned),
        "vector {index}: {row}"
    );
    assert_eq!(ctx.trace, trace, "trace, vector {index}: {row}");
    check_words(groups, expected_groups, "groups", row, index);
    check_words(classes, expected_classes, "classes", row, index);
}

fn check_live(buffers: &mut Buffers, row: &str, index: usize) {
    let values = parse(row, "L");
    let &[op, line, queue, scene, n, kind, id, flags, ms, query_eax, out, ref tail @ ..] =
        values.as_slice()
    else {
        panic!("invalid live vector {index}: {row}");
    };
    assert_eq!(tail.len(), 162, "live vector {index}, CDB line {line:#x}");
    let (before, expected) = tail.split_at(81);
    assert_eq!(before[..2], [ms, 0], "live vector {index}: {row}");
    let offsets = [(0, 20), (ID_WORD, 20), (FLAGS_WORD, 20), (LIMIT_WORD, 3)];

    buffers.reset();
    let Buffers {
        groups,
        classes,
        reserved,
        ..
    } = buffers;
    let mut src = &before[2..];
    for (offset, size) in offsets {
        let (values, remaining) = src.split_at(size);
        groups[offset..][..size].copy_from_slice(values);
        src = remaining;
    }
    let class = 5 * 3001;
    classes[class..][..16].copy_from_slice(src);

    let mut sequence = Vec::new();
    if op == 0x55f0 {
        let mut count = n;
        let eax = register_object_55f0(
            groups,
            classes,
            &mut count,
            u64::from(ms),
            0,
            reserved,
            scene,
            0,
            None,
            None,
            flags,
            &mut sequence,
            |ctx, obj| {
                assert_eq!(obj, scene);
                ctx.push(0x24);
                0
            },
            |ctx, obj| {
                assert_eq!(obj, scene);
                ctx.push(0x2c);
                kind
            },
            |ctx, obj, assigned| {
                assert_eq!((obj, assigned), (scene, id));
                ctx.push(0x28);
                scene
            },
            |ctx, obj, interface, output| {
                assert_eq!((obj, interface, *output), (scene, 0x18, scene));
                ctx.push(0x18);
                *output = out;
                query_eax
            },
            |_, _, _, _| unreachable!("live registration property"),
            |_, _| unreachable!("live registration word"),
            |_, _, _, _| unreachable!("live registration format"),
            |_, _, _| unreachable!("live registration error"),
            |_, _, _, _, _, _| unreachable!("live registration delete"),
        );
        assert_eq!(
            (eax, count),
            (1, n.wrapping_add(1)),
            "live vector {index}: {row}"
        );
        assert_eq!(
            sequence,
            [0x24, 0x2c, 0x28, 0x18],
            "live vector {index}: {row}"
        );
        assert_eq!(
            groups[INTERFACE_WORD + (id & 0xffff) as usize],
            if query_eax != 0 { out } else { 0 },
            "live vector {index}: {row}"
        );
    } else {
        assert_eq!(op, 0x5ea0);
        let mut count = n.wrapping_add(1);
        let eax = unregister_object_5ea0(
            groups,
            classes,
            &mut count,
            ms,
            queue,
            scene,
            &mut sequence,
            |ctx, obj| {
                assert_eq!(obj, scene);
                ctx.push(0x24);
                id
            },
            |_, _| unreachable!("live unregister landscape"),
            |_, _, _, _| unreachable!("live unregister query"),
            |_, _, _, _| unreachable!("live unregister remove"),
            |_, _, _, _| unreachable!("live unregister format"),
            |_, _, _| unreachable!("live unregister error"),
        );
        assert_eq!((eax, count), (1, n), "live vector {index}: {row}");
        assert_eq!(sequence, [0x24], "live vector {index}: {row}");
    }

    let mut actual = Vec::with_capacity(81);
    actual.extend([ms, 0]);
    for (offset, size) in offsets {
        actual.extend_from_slice(&groups[offset..][..size]);
    }
    actual.extend_from_slice(&classes[class..][..16]);
    check_words(&actual, expected, "live snapshot", row, index);
}

#[test]
fn registration_vectors() {
    // World3D.dll 0x55f0 and 0x5ea0 in s7m31-packed.log and s7m31-live.log.
    let packed = r#"R 55f0 0 1 0 0 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 0 0 0 0 1 1 11000000 d 24 3c470100 0 2c 3c470100 1 28 3c470100 11000000 18 3c470100 80000000 3c470400 7 0 3c470100 bb8 11000000 1770 1 2328 3c470400 31ce 1 1a8d1 6f747541 1a8d2 50414d 2 bb9 1 bba 3c470100
R 55f0 8 1 0 0 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 0 0 0 0 0 0 0 3 28e0 100237ac 0 0 0
R 55f0 0 5 0 0 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 0 0 bb8 0 0 0 0 9 24 3c470100 0 2c 3c470100 5 28e0 100237d0 0 0 0
R 55f0 7 5 0 0 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 0 0 bb7 0 1 1 15070bb7 d 24 3c470100 0 2c 3c470100 5 28 3c470100 15070bb7 18 3c470100 80000000 3c470400 8 15eaec 3c470100 15f6a4 15070bb7 16025c 1 160e14 3c470400 161102 7000000 161103 bb8 18fee6 6f747541 18fee7 50414d 2 3a9d 1 3a9e 3c470100
R 55f0 0 0 0 0 0 1 1340b13b 0 1352bedf 0 4 3eaaaaab 0 ffffffff 0 c 161be0 ffffffff 158388 10203040 15b268 90001041 15e148 3c477777 161028 aaaaaaab 161bec aaaaaaaa 161bf0 44444444 1bf7ec aaaaaaaa 1bf7f0 44444444 3a758 2 3a75c 62ef77 3a760 62ef78 1 0 10000000 d 24 3c470100 0 2c 3c470100 0 28 3c470100 10000000 18 3c470100 80000000 3c470400 8 0 3c470100 bb8 10000000 2328 3c470400 2ee0 aaaaaa00 31ce 1 31d1 aaaaaa00 1a8d1 6f747541 1a8d2 50414d 2 0 3 3 3c470100
R 55f0 1 0 0 0 40600100 6 1340b13b 0 1352bedf 0 4 3eaaaaab 1 201 1 c 229b6c b 220318 10203040 2231f8 90001041 2260d8 3c477777 228fb4 aaaaaaab 229bf8 aaaaaaaa 229bfc 44444444 2877f8 aaaaaaaa 2877fc 44444444 3a758 2 3a75c 62ef77 3a760 62ef78 1 202 10010001 d 24 3c470100 0 2c 3c470100 0 28 3c470100 10010001 18 3c470100 0 3c470400 8 31fe4 3c470100 32b9c 10010001 33754 d0601141 3430c 0 34ec3 aaaa01ab 351d4 74696e75 351d5 44444400 4c8d4 aaaaaa00 2 0 3 3 3c470100
R 55f0 2 0 0 0 40600100 b 1340b13b 0 1352bedf 0 4 3eaaaaab 2 402 2 c 2f1af8 ffffffff 2e82a8 10203040 2eb188 90001041 2ee068 3c477777 2f0f40 aaaaaaab 2f1c04 aaaaaaaa 2f1c08 44444444 34f804 aaaaaaaa 34f808 44444444 3a758 2 3a75c 62ef77 3a760 62ef78 1 403 10020002 d 24 3c470100 0 2c 3c470100 0 28 3c470100 10020002 18 3c470100 80000000 3c470100 2f 63fc8 3c470100 64b80 10020002 65738 d0601141 662f0 3c470100 66ea6 aa02aaab 67194 3 671d7 aaaaaa00 7e8d7 24232221 7e8d8 28272625 7e8d9 2c2b2a29 7e8da 302f2e2d 7e8db 34333231 7e8dc 38373635 7e8dd 3c3b3a39 7e8de 403f3e3d 7e8df 44434241 7e8e0 48474645 7e8e1 4c4b4a49 7e8e2 504f4e4d 7e8e3 54535251 7e8e4 58575655 7e8e5 5c5b5a59 7e8e6 605f5e5d 7e8e7 64636261 7e8e8 68676665 7e8e9 6c6b6a69 7e8ea 706f6e6d 7e8eb 74737271 7e8ec 78777675 7e8ed 217b7a79 7e8ee 25242322 7e8ef 29282726 7e8f0 2d2c2b2a 7e8f1 31302f2e 7e8f2 35343332 7e8f3 39383736 7e8f4 3d3c3b3a 7e8f5 41403f3e 7e8f6 45444342 7e8f7 49484746 7e8f8 4d4c4b4a 7e8f9 51504f4e 7e8fa 55545352 7e8fb 59585756 7e8fc 5d5c5b5a 7e8fd 61605f5e 7e8fe 646362 2 0 3 3 3c470100
R 55f0 3 80000003 0 0 0 0 1340b13b 0 1352bedf 0 4 3eaaaaab 0 ffffffff 3 c 3b9a84 ffffffff 3b0238 10203040 3b3118 90001041 3b5ff8 3c477777 3b8ecc aaaaaaab 3b9c10 aaaaaaaa 3b9c14 44444444 417810 aaaaaaaa 417814 44444444 43404 2 43408 62ef77 4340c 62ef78 1 0 13030003 d 24 3c470100 0 2c 3c470100 80000003 28 3c470100 13030003 18 3c470100 80000000 3c470400 7 95fac 3c470100 96b64 13030003 982d4 3c470400 98e89 3aaaaab 99177 4 991da aaaaaa00 b08da aaaaaa00 2 232b 3 232e 3c470100
R 55f0 1 5 0 0 1 1 7530 0 1352bedf 0 4 3eaaaaab 0 0 0 0 0 0 0 9 24 3c470100 0 2c 3c470100 5 28e0 100237d0 0 0 0
R 55f0 1 5 0 0 1 1 7531 0 1352bedf 0 4 3eaaaaab 0 0 0 0 1 1 15010000 d 24 3c470100 0 2c 3c470100 5 28 3c470100 15010000 18 3c470100 80000000 3c470400 8 31fe3 3c470100 32b9b 15010000 33753 1 3430b 3c470400 34ec3 1 351b1 1 4c8b4 6f747541 4c8b5 50414d 2 3a9d 1 3a9e 3c470100
R 55f0 2 5 0 0 1 1 7531 0 1352bedf 0 4 3eaaaaab 0 0 0 2 2e82a0 7fffffff 2e82a4 ffffffff 1 1 15020002 d 24 3c470100 0 2c 3c470100 5 28 3c470100 15020002 18 3c470100 80000000 3c470400 8 63fc8 3c470100 64b80 15020002 65738 1 662f0 3c470400 66ea6 20000 67194 3 7e8d7 6f747541 7e8d8 50414d 2 3a9d 1 3a9e 3c470100
R 55f0 1 5 0 0 1 1 0 1 1352bedf 0 4 3eaaaaab 0 0 0 0 1 1 15010000 d 24 3c470100 0 2c 3c470100 5 28 3c470100 15010000 18 3c470100 80000000 3c470400 8 31fe3 3c470100 32b9b 15010000 33753 1 3430b 3c470400 34ec3 1 351b1 1 4c8b4 6f747541 4c8b5 50414d 2 3a9d 1 3a9e 3c470100
R 55f0 1 5 0 0 1 1 0 80000000 1352bedf 0 4 3eaaaaab 0 0 0 0 0 0 0 9 24 3c470100 0 2c 3c470100 5 28e0 100237d0 0 0 0
R 55f0 2 5 0 0 1 1 0 80000000 1352bedf 0 4 3eaaaaab 0 0 0 2 2e82a0 7fffffff 2e82a4 ffffffff 1 1 15020000 d 24 3c470100 0 2c 3c470100 5 28 3c470100 15020000 18 3c470100 80000000 3c470400 8 63fc6 3c470100 64b7e 15020000 65736 1 662ee 3c470400 66ea6 2 67194 1 7e897 6f747541 7e898 50414d 2 3a9d 1 3a9e 3c470100
R 55f0 5 5 0 0 1 1 23010 0 1352bedf 0 4 3eaaaaab 0 0 2 3 1328b0 80010501 54014c 1bae0 540154 1badf 1 1 15050003 d 24 3c470100 0 2c 3c470100 5 28 3c470100 15050003 18 3c470100 80000000 3c470400 8 f9f72 3c470100 fab2a 15050003 fb6e2 1 fc29a 3c470400 fce4f 5000000 fd13d 4 1148a0 6f747541 1148a1 50414d 2 3a9d 1 3a9e 3c470100
R 55f0 5 5 0 0 1 1 23010 0 1352bedf 1 4 3eaaaaab 0 0 2 3 1328b0 80010501 54014c 1bae0 540154 1badf 1 1 15050004 d 24 3c470100 0 2c 3c470100 5 28 3c470100 15050004 18 3c470100 80000000 3c470400 8 f9f73 3c470100 fab2b 15050004 fb6e3 1 fc29b 3c470400 fce50 5 fd13d 5 1148c0 6f747541 1148c1 50414d 2 3a9d 1 3a9e 3c470100
R 55f0 5 80000005 0 0 1 1 23010 0 1352bedf 1 4 3eaaaaab 0 0 2 3 1328b0 80010501 54014c 1bae0 540154 1badf 1 1 15050003 d 24 3c470100 0 2c 3c470100 80000005 28 3c470100 15050003 18 3c470100 80000000 3c470400 8 f9f72 3c470100 fab2a 15050003 fb6e2 1 fc29a 3c470400 fce4f 5000000 fd13d 4 1148a0 6f747541 1148a1 50414d 2 3a9d 1 3a9e 3c470100
R 55f0 5 5 0 0 1 1 23010 0 1352bedf 100 4 3eaaaaab 0 0 2 3 1328b0 80010501 54014c 1bae0 540154 1badf 1 1 15050003 d 24 3c470100 0 2c 3c470100 5 28 3c470100 15050003 18 3c470100 80000000 3c470400 8 f9f72 3c470100 fab2a 15050003 fb6e2 1 fc29a 3c470400 fce4f 5000000 fd13d 4 1148a0 6f747541 1148a1 50414d 2 3a9d 1 3a9e 3c470100
R 55f0 0 0 ff160037 0 20200220 0 1340b13b 0 1352bedf 0 4 3eaaaaab 0 ffffffff 0 3 161be0 6 15b268 80000001 3a758 1 1 0 10000000 10 24 3c470100 ff160037 24 3c470100 0 2c 3c470100 0 28 3c470100 10000000 18 3c470100 80000000 3c470400 4 0 3c470100 bb8 10000000 1770 a0200221 2328 3c470400 2 0 2 2 3c470100
R 55f0 1 0 ff160037 a0530002 20200220 5 1340b13b 0 1352bedf 0 4 3eaaaaab 1 fffffffe 0 3 229b6c ffffffff 2231f8 80000001 3a758 1 1 ffffffff 10010002 10 24 3c470100 ff160037 24 3c470100 a0530002 2c 3c470100 0 28 3c470100 10010002 18 3c470100 0 3c470400 7 31fe5 3c470100 32b9d 10010002 33755 20200220 34ec3 10000 351f4 74696e75 4c8f4 6f747541 4c8f5 50414d 2 0 2 2 3c470100
R 55f0 2 0 ff160037 a0530003 20200220 a 1340b13b 0 1352bedf 0 4 3eaaaaab 2 fffffffd 0 3 2f1af8 1 2eb188 80000001 3a758 1 1 fffffffe 10020003 10 24 3c470100 ff160037 24 3c470100 a0530003 2c 3c470100 0 28 3c470100 10020003 18 3c470100 80000000 3c470100 6 63fc9 3c470100 64b81 10020003 65739 20200220 662f1 3c470100 66ea6 2000000 67194 4 2 0 2 2 3c470100
R 55f0 3 0 ff160037 a0530004 20200220 f 1340b13b 0 1352bedf 0 4 3eaaaaab 3 fffffffc 0 3 3b9a84 6 3b3118 80000001 3a758 1 1 fffffffd 10030004 10 24 3c470100 ff160037 24 3c470100 a0530004 2c 3c470100 0 28 3c470100 10030004 18 3c470100 0 3c470100 54 95fad 3c470100 96b65 10030004 9771d 20200220 98e8a 3 991fa b4a39281 991fb 81e7d6c5 991fc c5b4a392 991fd 9281e7d6 991fe d6c5b4a3 991ff a39281e7 99200 e7d6c5b4 99201 b4a39281 99202 81e7d6c5 99203 c5b4a392 99204 9281e7d6 99205 d6c5b4a3 99206 a39281e7 99207 e7d6c5b4 99208 b4a39281 99209 81e7d6c5 9920a c5b4a392 9920b 9281e7d6 9920c d6c5b4a3 9920d a39281e7 9920e e7d6c5b4 9920f b4a39281 99210 81e7d6c5 99211 c5b4a392 99212 9281e7d6 99213 d6c5b4a3 99214 a39281e7 99215 e7d6c5b4 99216 b4a39281 99217 81e7d6c5 99218 c5b4a392 99219 9281e7d6 9921a d6c5b4a3 9921b a39281e7 9921c e7d6c5b4 9921d b4a39281 9921e 81e7d6c5 9921f c5b4a392 99220 9281e7d6 99221 c5b4a3 b08fa 24232221 b08fb 28272625 b08fc 2c2b2a29 b08fd 302f2e2d b08fe 34333231 b08ff 38373635 b0900 3c3b3a39 b0901 403f3e3d b0902 44434241 b0903 48474645 b0904 4c4b4a49 b0905 504f4e4d b0906 54535251 b0907 58575655 b0908 5c5b5a59 b0909 605f5e5d b090a 64636261 b090b 68676665 b090c 6c6b6a69 b090d 706f6e6d b090e 74737271 b090f 78777675 b0910 217b7a79 b0911 25242322 b0912 29282726 b0913 2d2c2b2a b0914 31302f2e b0915 35343332 b0916 39383736 b0917 3d3c3b3a b0918 41403f3e b0919 45444342 b091a 49484746 b091b 4d4c4b4a b091c 51504f4e b091d 55545352 b091e 59585756 b091f 5d5c5b5a b0920 61605f5e b0921 646362 2 0 2 2 3c470100
R 55f0 2 11 ff160037 a0530002 20200220 5 1340b13b 0 1352bedf 0 4 3eaaaaab 1 fffffffe 0 3 2f1af8 ffffffff 2eb184 80000001 6c47c 1 1 ffffffff 11020002 10 24 3c470100 ff160037 24 3c470100 a0530002 2c 3c470100 11 28 3c470100 11020002 18 3c470100 0 3c470400 7 63fc8 3c470100 64b80 11020002 65738 20200220 66ea6 20000 671d7 74696e75 7e8d7 6f747541 7e8d8 50414d 2 c749 2 c74b 3c470100
R 55f0 1 80000003 7 b0000bb7 60000000 5 1340b13b 0 1352bedf 0 4 3eaaaaab 0 0 0 1 229b6c bb7 1 1 13010bb7 10 24 3c470100 7 24 3c470100 b0000bb7 2c 3c470100 80000003 28 3c470100 13010bb7 18 3c470100 80000000 3c470400 9 32b9a 3c470100 33752 13010bb7 3430a 60000000 34ec2 3c470400 351b0 1000000 351b1 bb8 4c894 74696e75 63f94 6f747541 63f95 50414d 2 232b 1 232c 3c470100
R 55f0 1 80000003 7 b0000bb8 60000000 5 1340b13b 0 1352bedf 0 4 3eaaaaab 0 0 0 1 229b6c bb8 1 1 13010bb8 10 24 3c470100 7 24 3c470100 b0000bb8 2c 3c470100 80000003 28 3c470100 13010bb8 18 3c470100 80000000 3c470400 8 32b9b 3c470100 33753 13010bb8 3430b 60000000 34ec3 3c470400 351b1 b01 4c8b4 74696e75 63fb4 6f747541 63fb5 50414d 2 232b 1 232c 3c470100
R 55f0 6 5 64000007 64000007 1 0 1340b13b 0 1352bedf 0 3 7fc00000 0 0 0 3 60520c 3c470200 611928 8 60afcc 48 1 1 15060007 24 24 3c470100 64000007 24 3c470100 64000007 2c 3c470100 5 2c 3c470200 3 1708e 1013d520 1002382c 6 3 7 3c470200 1708e 1013d520 100237ec 6 5 7 3c470100 87e0 3c470200 1 28 3c470100 15060007 18 3c470100 80000000 3c470400 5 12bf59 3c470100 12cb11 15060007 12d6c9 49 12e281 3c470400 12ee33 6000000 2 3a9d 1 3a9e 3c470100
R 55f0 6 5 64000007 64000007 1 0 1340b13b 0 1352bedf 0 4 c6543210 0 0 0 3 60520c 3c470200 611928 8 60afcc 48 1 1 15060007 32 24 3c470100 64000007 24 3c470100 64000007 2c 3c470100 5 2c 3c470200 4 1708e 1013d520 1002382c 6 4 7 3c470200 16 3c470200 1 3c470300 14 3c470300 31 3c4705a0 c6543210 1708e 1013d520 10023818 0 c0ca8642 1708e 1013d520 100237ec 6 5 7 3c470100 87e0 3c470200 1 28 3c470100 15060007 18 3c470100 80000000 3c470400 5 12bf59 3c470100 12cb11 15060007 12d6c9 49 12e281 3c470400 12ee33 6000000 2 3a9d 1 3a9e 3c470100
R 55f0 6 5 64000007 64000007 1 5 1340b13b 0 1352bedf 0 4 7f806025 4 0 0 3 60520c 3c470200 611928 8 60afcc 48 1 1 15060007 32 24 3c470100 64000007 24 3c470100 64000007 2c 3c470100 5 2c 3c470200 4 1708e 1013d520 1002382c 6 4 7 3c470200 16 3c470200 0 3c470300 14 3c470300 31 3c4705a0 7f806025 1708e 1013d520 10023818 a0000000 7ff80c04 1708e 1013d520 100237ec 6 5 7 3c470100 87e0 3c470200 1 28 3c470100 15060007 18 3c470100 80000000 3c470400 8 12bf59 3c470100 12cb11 15060007 12d6c9 49 12e281 3c470400 12ee33 6000000 12f203 74696e75 146903 6f747541 146904 50414d 2 3a9d 1 3a9e 3c470100
R 55f0 6 5 64000007 64000007 1 5 1340b13b 0 1352bedf 0 4 1 0 0 0 3 60520c 3c470200 611928 8 60afcc 48 1 1 15060007 32 24 3c470100 64000007 24 3c470100 64000007 2c 3c470100 5 2c 3c470200 4 1708e 1013d520 1002382c 6 4 7 3c470200 16 3c470200 1 3c470300 14 3c470300 31 3c4705a0 1 1708e 1013d520 10023818 0 36a00000 1708e 1013d520 100237ec 6 5 7 3c470100 87e0 3c470200 1 28 3c470100 15060007 18 3c470100 80000000 3c470400 8 12bf59 3c470100 12cb11 15060007 12d6c9 49 12e281 3c470400 12ee33 6000000 12f203 74696e75 146903 6f747541 146904 50414d 2 3a9d 1 3a9e 3c470100
R 55f0 6 11 64000007 64000007 1 5 1340b13b 0 1352bedf 0 9 1 0 0 0 3 60520c 3c470200 611928 8 60afcc 48 1 1 11060007 24 24 3c470100 64000007 24 3c470100 64000007 2c 3c470100 11 2c 3c470200 9 1708e 1013d520 1002382c 6 9 7 3c470200 1708e 1013d520 100237ec 6 11 7 3c470100 87e0 3c470200 1 28 3c470100 11060007 18 3c470100 80000000 3c470400 8 12bf59 3c470100 12cb11 11060007 12d6c9 49 12e281 3c470400 12ee33 6000000 12f203 74696e75 146903 6f747541 146904 50414d 2 c749 1 c74a 3c470100
R 5ea0 0 1 0 0 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 0 0 0 0 0 0 0 3 24 3c470100 0 0 0
R 5ea0 8 1 11080020 11080020 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 0 0 0 0 0 0 0 6 24 3c470100 11080020 28e0 100238ec 0 0 0
R 5ea0 7 3 93070bb7 93070bb7 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 0 0 0 1 6d98b4 0 0 0 0 c 24 3c470100 93070bb7 1708e 1013d520 100238b8 93070bb7 7 0 28e0 1013d520 0 0 0
R 5ea0 7 3 93070bb7 93070bb7 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 0 0 0 1 6d98b4 80000000 0 0 0 c 24 3c470100 93070bb7 1708e 1013d520 100238b8 93070bb7 7 80000000 28e0 1013d520 0 0 0
R 5ea0 3 2 12030002 12030002 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 0 0 0 1 3b9a84 3 0 0 0 6 24 3c470100 12030002 28e0 10023894 0 0 0
R 5ea0 0 0 a0000000 a0000000 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 0 0 0 8 1554a8 3c470100 15e148 71087654 158388 44221567 15b268 84226473 161028 40b0701a 161be0 1 3a758 1 3a75c 3c470100 1 ffffffff 0 3 24 3c470100 a0000000 4 0 0 bb8 1352bedf 2328 0 31ce 0 1 0 0
R 5ea0 1 0 a0010bb7 a0010bb7 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 1 1 0 8 220310 3c470200 228fb0 71087654 2231f0 44221567 2260d0 84226473 229b68 40b0701a 229b6c bb8 3a758 1 3a75c 3c470100 1 0 0 3 24 3c470100 a0010bb7 4 32b9a 0 33752 1352bedf 34ec2 0 351b1 0 1 0 0
R 5ea0 2 0 a0020009 a0020009 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 2 2 0 6 2e53e4 3c470100 2ee084 71087654 2e82c4 44221567 2eb1a4 84226473 2f0f48 40b0701a 2f1af8 a 1 1 0 3 24 3c470100 a0020009 4 63fcf 0 64b87 1352bedf 662f7 0 67194 0 0
R 5ea0 5 0 a0050009 a0050009 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 5 5 0 e 53d288 3c470200 545f28 71087654 540168 44221567 543048 84226473 548dec 40b0701a 54999c a 53d274 40a050 3a758 6 3a75c 3c470100 3a760 3c470100 3a764 3c470100 3a768 3c470200 3a76c 3c470100 3a770 3c470200 1 4 0 3 24 3c470100 a0050009 4 f9f78 0 fab30 1352bedf fc2a0 0 fd13d 5 4 0 3 2 3c470200 3 3c470200 5 3c470200
R 5ea0 1 1 a1010000 a1010000 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 0 0 0 8 21d434 3c470100 2260d4 71087654 220314 44221567 2231f4 84226473 228fb4 40b0701a 229b6c 1 3d63c 1 3d640 3c470100 1 ffffffff 0 3 24 3c470100 a1010000 4 31fe3 0 32b9b 1352bedf 3430b 0 351b1 0 1 bb9 0
R 5ea0 3 3 a3030000 a3030000 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 0 0 0 8 3ad34c 3c470100 3b5fec 71087654 3b022c 44221567 3b310c 84226473 3b8ecc 40b0701a 3b9a84 1 43404 1 43408 3c470100 1 ffffffff 0 d 24 3c470100 a3030000 30 3c470000 3c470500 302 3c470500 fffffffe 3c470600 10 3c470600 3c470100 4 95fa9 0 96b61 1352bedf 982d1 0 99177 0 1 232b 0
R 5ea0 4 3 a3040bb7 a3040bb7 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 1 1 0 8 4781b4 3c470200 480e54 71087654 47b094 44221567 47df74 84226473 481a0c 40b0701a 481a10 bb8 43404 1 43408 3c470100 1 0 0 6 24 3c470100 a3040bb7 30 3c470000 0 4 c8b43 0 c96fb 1352bedf cae6b 0 cb15a 0 1 232b 0
R 5ea0 5 3 a3050009 a3050009 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 2 2 0 6 53d288 3c470100 545f28 71087654 540168 44221567 543048 84226473 548dec 40b0701a 54999c a 1 1 0 a 24 3c470100 a3050009 30 3c470000 3c470500 302 3c470500 0 3c470600 4 f9f78 0 fab30 1352bedf fc2a0 0 fd13d 0 0
R 5ea0 6 3 a3060009 a3060009 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 3 3 0 d 605214 3c470200 60deb4 71087654 6080f4 44221567 60afd4 84226473 610d78 40b0701a 611928 a 43404 6 43408 3c470200 4340c 3c470100 43410 3c470100 43414 3c470200 43418 3c470100 4341c 3c470200 1 2 0 6 24 3c470100 a3060009 30 3c470000 0 4 12bf5b 0 12cb13 1352bedf 12e283 0 12f120 0 3 232b 4 232e 3c470200 2330 3c470200
R 5ea0 7 3 a3070009 a3070009 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 4 4 0 d 6cd1a0 3c470100 6d5e40 71087654 6d0080 44221567 6d2f60 84226473 6d8d04 40b0701a 6d98b4 b 43404 6 43408 3c470100 4340c 3c470100 43410 3c470100 43414 3c470200 43418 3c470100 4341c 3c470200 1 3 0 d 24 3c470100 a3070009 30 3c470000 3c470500 302 3c470500 fffffffe 3c470600 10 3c470600 3c470100 3 15df3e 0 15eaf6 1352bedf 160266 0 4 232b 3 232d 3c470200 232e 3c470200 2330 3c470200
R 5ea0 2 3 a3020009 a3020009 1 1 1340b13b 0 ffffffff 0 4 3eaaaaab 7 7 0 e 2e53e4 3c470200 2ee084 71087654 2e82c4 44221567 2eb1a4 84226473 2f0f48 40b0701a 2f1af8 a 2e53d8 40a050 43404 6 43408 3c470100 4340c 3c470100 43410 3c470100 43414 3c470200 43418 3c470100 4341c 3c470100 1 6 0 6 24 3c470100 a3020009 30 3c470000 0 4 63fcf 0 64b87 ffffffff 662f7 0 67194 7 3 232b 3 232d 3c470200 232f 3c470100
R 5ea0 3 3 a3030009 a3030009 1 1 1340b13b 0 0 0 4 3eaaaaab 8 8 0 9 3ad370 3c470100 3b6010 71087654 3b0250 44221567 3b3130 84226473 3b8ed4 40b0701a 3b9a84 a 3ad368 40a050 43404 ffffffff 43408 3c470100 1 7 0 d 24 3c470100 a3030009 30 3c470000 3c470500 302 3c470500 fffffffe 3c470600 10 3c470600 3c470100 3 95fb2 3c470200 96b6a 0 982da 0 0
R 5ea0 4 3 a3040009 a3040009 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 9 9 0 9 4752fc 3c470200 47df9c 71087654 4781dc 44221567 47b0bc 84226473 480e60 40b0701a 481a10 a 4752f8 40a050 43404 1 43408 3c470200 1 8 0 6 24 3c470100 a3040009 30 3c470000 0 4 c7f95 0 c8b4d 1352bedf ca2bd 0 cb15a 9 0
R 5ea0 4 4 a4040000 a4040000 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 0 0 0 8 4752d8 3c470100 47df78 71087654 4781b8 44221567 47b098 84226473 480e58 40b0701a 481a10 1 462e8 1 462ec 3c470100 1 ffffffff 0 d 24 3c470100 a4040000 30 3c470000 3c470500 302 3c470500 fffffffe 3c470600 10 3c470600 3c470100 4 c7f8c 0 c8b44 1352bedf ca2b4 0 cb15a 0 1 2ee4 0
R 5ea0 6 5 a5060009 a5060009 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 9 9 0 9 605214 3c470200 60deb4 71087654 6080f4 44221567 60afd4 84226473 610d78 40b0701a 611928 a 605210 40a050 491cc 1 491d0 3c470200 1 8 0 3 24 3c470100 a5060009 4 12bf5b 0 12cb13 1352bedf 12e283 0 12f120 9 0
R 5ea0 0 f af000009 af000009 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab 9 9 0 9 1554cc 3c470200 15e16c 71087654 1583ac 44221567 15b28c 84226473 161030 40b0701a 161be0 a 1554c8 40a050 666b4 1 666b8 3c470200 1 8 0 3 24 3c470100 af000009 4 9 0 bc1 1352bedf 2331 0 31ce 9 0"#;
    let live = r#"L 55f0 18b1 3534a40 b0665b4 0 1 11000000 1 1340b13b 1 b0666e8 1340b13b 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 1340b13b 0 b0665b4 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 11000000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 1 0 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0
L 55f0 2955 3534a40 b096d4c c 5 1500000c 0 1340b13b 0 b096d4c 1340b13b 0 b0665b4 3765590 3765210 b081178 b089da0 b08a4f0 b08dc20 b08c480 3c39f18 3c3cd50 d276010 d278170 0 0 0 0 0 0 0 0 11000000 1b000001 1b000002 17000003 13000004 13000005 13000006 13000007 14000008 14000009 1400000a 1400000b 0 0 0 0 0 0 0 0 1 1 1 1 1 1 1 1 1 1 1 1 0 0 0 0 0 0 0 0 c 0 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 1340b13b 0 b0665b4 3765590 3765210 b081178 b089da0 b08a4f0 b08dc20 b08c480 3c39f18 3c3cd50 d276010 d278170 b096d4c 0 0 0 0 0 0 0 11000000 1b000001 1b000002 17000003 13000004 13000005 13000006 13000007 14000008 14000009 1400000a 1400000b 1500000c 0 0 0 0 0 0 0 1 1 1 1 1 1 1 1 1 1 1 1 0 0 0 0 0 0 0 0 d 0 1 1 b096d4c 0 0 0 0 0 0 0 0 0 0 0 0 0 0
L 55f0 2cbe 3534a40 b08e4dc d 5 1500000d 0 1340b13b 0 b08e4dc 1340b13b 0 b0665b4 3765590 3765210 b081178 b089da0 b08a4f0 b08dc20 b08c480 3c39f18 3c3cd50 d276010 d278170 b096d4c 0 0 0 0 0 0 0 11000000 1b000001 1b000002 17000003 13000004 13000005 13000006 13000007 14000008 14000009 1400000a 1400000b 1500000c 0 0 0 0 0 0 0 1 1 1 1 1 1 1 1 1 1 1 1 0 0 0 0 0 0 0 0 d 0 1 1 b096d4c 0 0 0 0 0 0 0 0 0 0 0 0 0 0 1340b13b 0 b0665b4 3765590 3765210 b081178 b089da0 b08a4f0 b08dc20 b08c480 3c39f18 3c3cd50 d276010 d278170 b096d4c b08e4dc 0 0 0 0 0 0 11000000 1b000001 1b000002 17000003 13000004 13000005 13000006 13000007 14000008 14000009 1400000a 1400000b 1500000c 1500000d 0 0 0 0 0 0 1 1 1 1 1 1 1 1 1 1 1 1 0 0 0 0 0 0 0 0 e 0 1 2 b096d4c b08e4dc 0 0 0 0 0 0 0 0 0 0 0 0 0
L 5ea0 22452 3534a40 b096d4c 16 5 1500000c 0 1352bedf 0 0 1352bedf 0 b0665b4 3765590 3765210 b081178 b089da0 b08a4f0 b08dc20 b08c480 3c39f18 3c3cd50 d276010 d278170 b096d4c b08e4dc d27fdd8 d27c5a8 d27ce28 d28d140 d28fff0 d290f80 11000000 1b000001 1b000002 17000003 13000004 13000005 13000006 13000007 14000008 14000009 1400000a 1400000b 1500000c 1500000d 1400000e 1400000f 19000010 19000011 19000012 19000013 1 1 1 1 1 1 1 1 1 1 1 1 0 0 1 1 0 0 0 0 1d 0 1 2 b096d4c b08e4dc 0 0 0 0 0 0 0 0 0 0 0 0 0 1352bedf 0 b0665b4 3765590 3765210 b081178 b089da0 b08a4f0 b08dc20 b08c480 3c39f18 3c3cd50 d276010 d278170 0 b08e4dc d27fdd8 d27c5a8 d27ce28 d28d140 d28fff0 d290f80 11000000 1b000001 1b000002 17000003 13000004 13000005 13000006 13000007 14000008 14000009 1400000a 1400000b 1352bedf 1500000d 1400000e 1400000f 19000010 19000011 19000012 19000013 1 1 1 1 1 1 1 1 1 1 1 1 0 0 1 1 0 0 0 0 1d 0 1 1 b08e4dc b08e4dc 0 0 0 0 0 0 0 0 0 0 0 0 0
L 5ea0 22597 3534a40 b08e4dc 15 5 1500000d 0 1352bedf 0 0 1352bedf 0 b0665b4 3765590 3765210 b081178 b089da0 b08a4f0 b08dc20 b08c480 3c39f18 3c3cd50 d276010 d278170 0 b08e4dc d27fdd8 d27c5a8 d27ce28 d28d140 d28fff0 d290f80 11000000 1b000001 1b000002 17000003 13000004 13000005 13000006 13000007 14000008 14000009 1400000a 1400000b 1352bedf 1500000d 1400000e 1400000f 19000010 19000011 19000012 19000013 1 1 1 1 1 1 1 1 1 1 1 1 0 0 1 1 0 0 0 0 1d 0 1 1 b08e4dc b08e4dc 0 0 0 0 0 0 0 0 0 0 0 0 0 1352bedf 0 b0665b4 3765590 3765210 b081178 b089da0 b08a4f0 b08dc20 b08c480 3c39f18 3c3cd50 d276010 d278170 0 0 d27fdd8 d27c5a8 d27ce28 d28d140 d28fff0 d290f80 11000000 1b000001 1b000002 17000003 13000004 13000005 13000006 13000007 14000008 14000009 1400000a 1400000b 1352bedf 1352bedf 1400000e 1400000f 19000010 19000011 19000012 19000013 1 1 1 1 1 1 1 1 1 1 1 1 0 0 1 1 0 0 0 0 1d 0 1 0 b08e4dc b08e4dc 0 0 0 0 0 0 0 0 0 0 0 0 0
L 5ea0 225ff 3534a40 b0665b4 14 1 11000000 0 1352bedf 0 0 1352bedf 0 b0665b4 3765590 3765210 b081178 b089da0 b08a4f0 b08dc20 b08c480 3c39f18 3c3cd50 d276010 d278170 0 0 d27fdd8 d27c5a8 d27ce28 d28d140 d28fff0 d290f80 11000000 1b000001 1b000002 17000003 13000004 13000005 13000006 13000007 14000008 14000009 1400000a 1400000b 1352bedf 1352bedf 1400000e 1400000f 19000010 19000011 19000012 19000013 1 1 1 1 1 1 1 1 1 1 1 1 0 0 1 1 0 0 0 0 1d 0 1 0 b08e4dc b08e4dc 0 0 0 0 0 0 0 0 0 0 0 0 0 1352bedf 0 0 3765590 3765210 b081178 b089da0 b08a4f0 b08dc20 b08c480 3c39f18 3c3cd50 d276010 d278170 0 0 d27fdd8 d27c5a8 d27ce28 d28d140 d28fff0 d290f80 1352bedf 1b000001 1b000002 17000003 13000004 13000005 13000006 13000007 14000008 14000009 1400000a 1400000b 1352bedf 1352bedf 1400000e 1400000f 19000010 19000011 19000012 19000013 1 1 1 1 1 1 1 1 1 1 1 1 0 0 1 1 0 0 0 0 1d 0 1 0 b08e4dc b08e4dc 0 0 0 0 0 0 0 0 0 0 0 0 0"#;
    let mut buffers = Buffers::new();
    for (index, row) in packed.lines().enumerate() {
        check_packed(&mut buffers, row, index);
    }
    for (index, row) in live.lines().enumerate() {
        check_live(&mut buffers, row, index);
    }
}

#[test]
fn registration_borrow_at_thirty_seconds() {
    // World3D.dll 0x588f..0x58a6. The previous stamp is 0xffffffff.
    // With high=0x80000000 the borrow sets OF but clears SF. JG does
    // not skip the low-word comparison at 30000 and 30001 ms.
    let rows = r#"R 55f0 0 5 0 0 1 1 752f 1 1352bedf 0 4 3eaaaaab 0 0 0 1 158388 ffffffff 1 1 15000001 d 24 3c470100 0 2c 3c470100 5 28 3c470100 15000001 18 3c470100 80000000 3c470400 7 1 3c470100 bb9 15000001 1771 1 2329 3c470400 31ce 2 1a8f1 6f747541 1a8f2 50414d 2 3a9d 1 3a9e 3c470100
R 55f0 0 5 0 0 1 1 7530 1 1352bedf 0 4 3eaaaaab 0 0 0 1 158388 ffffffff 1 1 15000000 d 24 3c470100 0 2c 3c470100 5 28 3c470100 15000000 18 3c470100 80000000 3c470400 7 0 3c470100 bb8 15000000 1770 1 2328 3c470400 31ce 1 1a8d1 6f747541 1a8d2 50414d 2 3a9d 1 3a9e 3c470100
R 55f0 0 5 0 0 1 1 752f 80000000 1352bedf 0 4 3eaaaaab 0 0 0 1 158388 ffffffff 0 0 0 9 24 3c470100 0 2c 3c470100 5 28e0 100237d0 0 0 0
R 55f0 0 5 0 0 1 1 7530 80000000 1352bedf 0 4 3eaaaaab 0 0 0 1 158388 ffffffff 1 1 15000000 d 24 3c470100 0 2c 3c470100 5 28 3c470100 15000000 18 3c470100 80000000 3c470400 7 0 3c470100 bb8 15000000 1770 1 2328 3c470400 31ce 1 1a8d1 6f747541 1a8d2 50414d 2 3a9d 1 3a9e 3c470100"#;
    let mut buffers = Buffers::new();
    for (index, row) in rows.lines().enumerate() {
        check_packed(&mut buffers, row, index);
    }
}

#[test]
fn registration_reloads_limit_after_removal() {
    // World3D.dll 0x5fc2..0x5fd1. The callback changes the limit
    // from 1 to 13, so slot zero is no longer the end of the table.
    let rows = r#"R 5ea0 0 3 13000000 13000000 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab c 1 0 4 1554a8 3c470100 161be0 1 43404 1 43408 3c470100 1 0 0 d 24 3c470100 13000000 30 3c470000 3c470500 302 3c470500 fffffffe 3c470600 10 3c470600 3c470100 3 0 0 bb8 1352bedf 31ce d 1 232b 0
R 5ea0 0 4 14000000 14000000 1 1 1340b13b 0 1352bedf 0 4 3eaaaaab c 1 0 4 1554a8 3c470100 161be0 1 462e8 1 462ec 3c470100 1 0 0 d 24 3c470100 14000000 30 3c470000 3c470500 302 3c470500 fffffffe 3c470600 10 3c470600 3c470100 3 0 0 bb8 1352bedf 31ce d 1 2ee4 0"#;
    let mut buffers = Buffers::new();
    for (index, row) in rows.lines().enumerate() {
        check_packed(&mut buffers, row, index);
    }
}

#[test]
#[ignore = "requires native World3D.dll vectors and AutoMAP snapshots"]
fn registration_matches_original_full() {
    let mut buffers = Buffers::new();
    for (env, count, check) in [
        (
            "FPARKAN_S7M31_PACKED",
            278,
            check_packed as fn(&mut Buffers, &str, usize),
        ),
        ("FPARKAN_S7M31_LIVE", 6, check_live),
    ] {
        let path = std::env::var_os(env).unwrap_or_else(|| panic!("set {env}"));
        let text = std::fs::read_to_string(path).unwrap();
        let mut rows = text.lines();
        for index in 0..count {
            check(&mut buffers, rows.next().unwrap(), index);
        }
        assert_eq!(rows.next(), Some(format!("OK {count}").as_str()));
        assert_eq!(rows.next(), None);
    }
}
