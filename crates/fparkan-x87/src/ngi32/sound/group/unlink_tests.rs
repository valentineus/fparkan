use std::panic::{catch_unwind, AssertUnwindSafe};

use super::*;

const BASE: u32 = 0x3d600000;
const SOUND: u32 = BASE + 0x200;
const OTHER_SOUND: u32 = BASE + 0x300;
const GROUP: u32 = BASE + 0x400;
const LINK_A: u32 = BASE + 0x480;
const FIRST_GROUP: u32 = BASE + 0x500;
const PREVIOUS_GROUP: u32 = BASE + 0x580;
const NEXT_GROUP: u32 = BASE + 0x600;
const RECORDS: u32 = BASE + 0x1000;
const REPLACEMENT_RECORDS: u32 = BASE + 0x2000;
const FIRST_INTERFACE: u32 = BASE + 0x6100;
const INITIAL_HRESULT: u32 = 0x13579ace;

#[derive(Default)]
struct Fixture {
    options: u32,
    trace: Vec<u32>,
    stops: u32,
    releases: u32,
    frees: u32,
}

impl Fixture {
    fn record(&mut self, heap: &Heap, sound: &Sound, globals: &Globals, op: u32, pointer: u32) {
        let singleton = sound.singleton_3a580;
        assert!(matches!(singleton, SOUND | OTHER_SOUND));
        self.trace.extend([
            op,
            pointer,
            heap.word(singleton + 0x70, 0),
            heap.word(PREVIOUS_GROUP + 0x1c, 0),
            globals.hresult,
        ]);
    }

    fn stop(
        &mut self,
        heap: &mut Heap,
        sound: &mut Sound,
        globals: &mut Globals,
        pointer: u32,
    ) -> u32 {
        self.record(heap, sound, globals, 1, pointer);
        self.stops += 1;
        if self.stops == 1 {
            if self.options & 1 != 0 {
                heap.set_word(GROUP + 0x14, REPLACEMENT_RECORDS, 0);
            }
            if self.options & 2 != 0 {
                sound.singleton_3a580 = OTHER_SOUND;
            }
            if self.options & 4 != 0 {
                heap.set_word(GROUP + 0xc, 0, 0);
            }
        }
        let base = if self.options & 8 != 0 {
            0x88880700
        } else {
            0x78880700
        };
        base + self.stops
    }

    fn release(
        &mut self,
        heap: &mut Heap,
        sound: &mut Sound,
        globals: &mut Globals,
        pointer: u32,
    ) -> u32 {
        self.record(heap, sound, globals, 2, pointer);
        self.releases += 1;
        0x23980000 + self.releases
    }

    fn delete(
        heap: &mut Heap,
        fixture: &mut Self,
        sound: &Sound,
        globals: &Globals,
        pointer: u32,
        rva: u32,
    ) -> u32 {
        if pointer == GROUP {
            assert_eq!(rva, 0xdaa9);
        } else {
            assert_eq!(rva, 0xda33);
        }
        if pointer == 0 {
            return 0;
        }
        assert!(matches!(pointer, GROUP | RECORDS | REPLACEMENT_RECORDS));
        fixture.record(heap, sound, globals, 3, pointer);
        fixture.frees += 1;
        0x1000 + fixture.frees
    }
}

fn fresh(
    layout: u32,
    count: u32,
    refs: u32,
    mask: u32,
    options: u32,
) -> (Fixture, Heap, Sound, Globals) {
    let mut heap = Heap::default();
    heap.blocks.insert(SOUND, vec![0; 0x88 / 4]);
    heap.blocks.insert(OTHER_SOUND, vec![0; 0x88 / 4]);
    for address in [GROUP, LINK_A, FIRST_GROUP, PREVIOUS_GROUP, NEXT_GROUP] {
        heap.blocks.insert(address, vec![0; 8]);
    }
    let head = match layout {
        0 => GROUP,
        1 => PREVIOUS_GROUP,
        _ => FIRST_GROUP,
    };
    heap.set_word(SOUND + 0x70, head, 0);
    heap.set_word(OTHER_SOUND + 0x70, GROUP, 0);
    heap.set_word(FIRST_GROUP + 0x1c, LINK_A, 0);
    heap.set_word(LINK_A + 0x1c, PREVIOUS_GROUP, 0);
    heap.set_word(PREVIOUS_GROUP + 0x1c, GROUP, 0);
    heap.set_word(GROUP + 0x1c, if layout == 3 { 0 } else { NEXT_GROUP }, 0);
    heap.set_word(NEXT_GROUP + 0x1c, 0, 0);
    heap.set_word(GROUP, 0x44445555, 0);
    heap.set_word(GROUP + 4, refs, 0);
    heap.set_word(GROUP + 0xc, count, 0);
    let base = if (count as i32) > 0 || options & 1 != 0 {
        RECORDS
    } else {
        0
    };
    heap.set_word(GROUP + 0x14, base, 0);
    for (b, base) in [(0, RECORDS), (1, REPLACEMENT_RECORDS)] {
        heap.blocks.insert(base, vec![0; 3 * 34]);
        for j in 0..3 {
            let record = base + 0x88 * j;
            let interface = FIRST_INTERFACE + 16 * (j + 3 * b);
            let buffer = if mask & (1 << j) == 0 { 0 } else { interface };
            let spatial = if mask & (8 << j) == 0 {
                0
            } else {
                interface + 8
            };
            heap.set_word(record, buffer, 0);
            heap.set_word(record + 4, spatial, 0);
            heap.set_word(record + 0x6c, 0xeeddaabb + j, 0);
            heap.set_word(record + 0x80, 0x5533aa11 + j, 0);
        }
    }
    let fixture = Fixture {
        options,
        ..Fixture::default()
    };
    let sound = Sound {
        singleton_3a580: SOUND,
        ..Sound::default()
    };
    let globals = Globals {
        hresult: INITIAL_HRESULT,
        driver_ptr: 0,
        draw: 0,
        device: 0,
        window: 0,
    };
    (fixture, heap, sound, globals)
}

fn replay(input: &str) -> (usize, usize, Option<usize>) {
    let mut total = None;
    let mut tested = 0;
    let mut faults = 0;
    for (index, line) in input.lines().filter(|line| !line.is_empty()).enumerate() {
        let mut fields = line.split_whitespace();
        let kind = fields.next().unwrap();
        assert!(total.is_none());
        if kind == "OK" {
            total = Some(fields.next().unwrap().parse().unwrap());
            assert!(fields.next().is_none());
            continue;
        }
        let mut words = fields.map(|word| u32::from_str_radix(word, 16).unwrap());
        if kind == "F" {
            let [k, ip, access, addr, vtable, refs, head] =
                std::array::from_fn(|_| words.next().unwrap());
            assert!(words.next().is_none());
            let (mut fixture, mut heap, mut sound, mut globals) = fresh(1, 0, 1, 0, 0);
            match k {
                0 => sound.singleton_3a580 = 0,
                1 => heap.set_word(SOUND + 0x70, 0, 0),
                2 => heap.set_word(PREVIOUS_GROUP + 0x1c, 0, 0),
                3 => heap.set_word(GROUP + 0xc, 1, 0),
                _ => panic!("unknown unlink fault case {k}"),
            }
            let failure = catch_unwind(AssertUnwindSafe(|| {
                release_group_da90(
                    &mut fixture,
                    &mut heap,
                    &mut sound,
                    &mut globals,
                    GROUP,
                    Fixture::stop,
                    Fixture::release,
                    Fixture::delete,
                )
            }))
            .expect_err("expected an unmapped read");
            assert_eq!(
                failure.downcast_ref::<String>().unwrap(),
                &format!("Ngi32.dll RVA {ip:#x}: access to unmapped address {addr:#x}"),
                "unlink row {index}"
            );
            assert_eq!(access, 0);
            assert_eq!(
                [
                    heap.word(GROUP, 0),
                    heap.word(GROUP + 4, 0),
                    heap.word(SOUND + 0x70, 0)
                ],
                [vtable, refs, head],
                "unlink row {index}"
            );
            assert_eq!(globals.hresult, INITIAL_HRESULT);
            assert!(fixture.trace.is_empty(), "unlink row {index}");
            faults += 1;
            continue;
        }

        assert_eq!(kind, "D");
        let [direct, layout, count, refs, mask, options, eax, hr, singleton, head, other_head, previous_link, vtable, refs_after, count_after, records_after, link_after] =
            std::array::from_fn(|_| words.next().unwrap());
        let (mut fixture, mut heap, mut sound, mut globals) =
            fresh(layout, count, refs, mask, options);
        let result = if direct == 1 {
            destroy_group_d980(
                &mut fixture,
                &mut heap,
                &mut sound,
                &mut globals,
                GROUP,
                Fixture::stop,
                Fixture::release,
                Fixture::delete,
            )
        } else {
            release_group_da90(
                &mut fixture,
                &mut heap,
                &mut sound,
                &mut globals,
                GROUP,
                Fixture::stop,
                Fixture::release,
                Fixture::delete,
            )
        };
        assert_eq!(
            [
                result,
                globals.hresult,
                sound.singleton_3a580,
                heap.word(SOUND + 0x70, 0),
                heap.word(OTHER_SOUND + 0x70, 0),
                heap.word(PREVIOUS_GROUP + 0x1c, 0),
                heap.word(GROUP, 0),
                heap.word(GROUP + 4, 0),
                heap.word(GROUP + 0xc, 0),
                heap.word(GROUP + 0x14, 0),
                heap.word(GROUP + 0x1c, 0)
            ],
            [
                eax,
                hr,
                singleton,
                head,
                other_head,
                previous_link,
                vtable,
                refs_after,
                count_after,
                records_after,
                link_after
            ],
            "unlink row {index}",
        );
        if (count as i32) > 0 {
            let bases = [RECORDS, REPLACEMENT_RECORDS];
            for base in &bases[..1 + (options & 1) as usize] {
                for j in 0..count.min(3) {
                    let record = base + 0x88 * j;
                    for offset in [0, 4, 0x6c, 0x80] {
                        assert_eq!(
                            heap.word(record + offset, 0),
                            words.next().unwrap(),
                            "unlink row {index}, record {record:#x}, offset {offset:#x}"
                        );
                    }
                }
            }
        }
        let trace_len = words.next().unwrap() as usize;
        let trace: Vec<_> = words.collect();
        assert_eq!(trace.len(), trace_len, "unlink row {index}");
        assert_eq!(fixture.trace, trace, "unlink row {index} calls");
        tested += 1;
    }
    (tested, faults, total)
}

#[test]
fn group_unlink_matches_original() {
    assert_eq!(replay(UNLINK_VECTORS), (36, 4, None));
}

#[test]
#[ignore = "requires the native s7m21-unlink.log table"]
fn group_matches_original_full_unlink() {
    let path = std::env::var_os("FPARKAN_S7M21_UNLINK").expect("set FPARKAN_S7M21_UNLINK");
    assert_eq!(
        replay(&std::fs::read_to_string(path).unwrap()),
        (1216, 4, Some(1220))
    );
}

// GOG Ngi32.dll SHA-256 BAB9840D94F4E4E74FFC26677724FA896CF4823845504D09A9E025F80016EDF5.
// Rows from s7m21-unlink.log for RVAs 0xd980 and 0xda90.
const UNLINK_VECTORS: &str = r#"D 0 0 0 0 0 0 ffffffff 13579ace 3d600200 3d600600 3d600400 3d600400 100316f0 ffffffff 0 0 3d600600 5 3 3d600400 3d600600 3d600400 13579ace
D 0 0 0 1 0 0 0 13579ace 3d600200 3d600600 3d600400 3d600400 100316f0 0 0 0 3d600600 5 3 3d600400 3d600600 3d600400 13579ace
D 0 0 0 80000000 0 0 7fffffff 13579ace 3d600200 3d600400 3d600400 3d600400 44445555 7fffffff 0 0 3d600600 0
D 0 0 0 80000001 0 0 80000000 13579ace 3d600200 3d600600 3d600400 3d600400 100316f0 80000000 0 0 3d600600 5 3 3d600400 3d600600 3d600400 13579ace
D 0 0 0 ffffffff 0 1 fffffffe 13579ace 3d600200 3d600600 3d600400 3d600400 100316f0 fffffffe 0 3d601000 3d600600 a 3 3d601000 3d600600 3d600400 13579ace 3 3d600400 3d600600 3d600400 13579ace
D 0 0 1 0 0 0 ffffffff 13579ace 3d600200 3d600600 3d600400 3d600400 100316f0 ffffffff 1 3d601000 3d600600 0 0 eeddaabb 5533aa11 a 3 3d601000 3d600600 3d600400 13579ace 3 3d600400 3d600600 3d600400 13579ace
D 0 0 1 0 1 f ffffffff 88880701 3d600300 3d600400 3d600600 3d600400 100316f0 ffffffff 0 3d602000 3d600600 3d606100 0 0 55000011 0 0 eeddaabb 5533aa11 14 1 3d606100 3d600400 3d600400 13579ace 2 3d606130 3d600600 3d600400 88880701 3 3d602000 3d600600 3d600400 88880701 3 3d600400 3d600600 3d600400 88880701
D 0 0 1 0 8 0 ffffffff 13579ace 3d600200 3d600600 3d600400 3d600400 100316f0 ffffffff 1 3d601000 3d600600 0 0 eeddaabb 5533aa11 f 2 3d606108 3d600600 3d600400 13579ace 3 3d601000 3d600600 3d600400 13579ace 3 3d600400 3d600600 3d600400 13579ace
D 0 0 1 1 1 1 0 78880701 3d600200 3d600600 3d600400 3d600400 100316f0 0 1 3d602000 3d600600 3d606100 0 0 55000011 0 0 eeddaabb 5533aa11 14 1 3d606100 3d600400 3d600400 13579ace 2 3d606130 3d600600 3d600400 78880701 3 3d602000 3d600600 3d600400 78880701 3 3d600400 3d600600 3d600400 78880701
D 0 0 1 1 8 1 0 13579ace 3d600200 3d600600 3d600400 3d600400 100316f0 0 1 3d601000 3d600600 0 0 eeddaabb 5533aa11 0 3d606138 eeddaabb 5533aa11 f 2 3d606108 3d600600 3d600400 13579ace 3 3d601000 3d600600 3d600400 13579ace 3 3d600400 3d600600 3d600400 13579ace
D 0 0 1 80000001 0 1 80000000 13579ace 3d600200 3d600600 3d600400 3d600400 100316f0 80000000 1 3d601000 3d600600 0 0 eeddaabb 5533aa11 0 0 eeddaabb 5533aa11 a 3 3d601000 3d600600 3d600400 13579ace 3 3d600400 3d600600 3d600400 13579ace
D 0 0 1 ffffffff 8 1 fffffffe 13579ace 3d600200 3d600600 3d600400 3d600400 100316f0 fffffffe 1 3d601000 3d600600 0 0 eeddaabb 5533aa11 0 3d606138 eeddaabb 5533aa11 f 2 3d606108 3d600600 3d600400 13579ace 3 3d601000 3d600600 3d600400 13579ace 3 3d600400 3d600600 3d600400 13579ace
D 0 0 3 0 9 8 ffffffff 88880701 3d600200 3d600600 3d600400 3d600400 100316f0 ffffffff 3 3d601000 3d600600 0 0 0 55000011 0 0 eeddaabc 5533aa12 0 0 eeddaabd 5533aa13 19 1 3d606100 3d600400 3d600400 13579ace 2 3d606108 3d600600 3d600400 88880701 2 3d606100 3d600600 3d600400 88880701 3 3d601000 3d600600 3d600400 88880701 3 3d600400 3d600600 3d600400 88880701
D 0 0 3 0 2f 8 ffffffff 88880703 3d600200 3d600600 3d600400 3d600400 100316f0 ffffffff 3 3d601000 3d600600 0 0 0 55000011 0 0 0 55000012 0 0 0 55000013 32 1 3d606100 3d600400 3d600400 13579ace 1 3d606110 3d600400 3d600400 88880701 1 3d606120 3d600400 3d600400 88880702 2 3d606108 3d600600 3d600400 88880703 2 3d606100 3d600600 3d600400 88880703 2 3d606110 3d600600 3d600400 88880703 2 3d606128 3d600600 3d600400 88880703 2 3d606120 3d600600 3d600400 88880703 3 3d601000 3d600600 3d600400 88880703 3 3d600400 3d600600 3d600400 88880703
D 0 0 3 2 0 0 1 13579ace 3d600200 3d600400 3d600400 3d600400 44445555 1 3 3d601000 3d600600 0 0 eeddaabb 5533aa11 0 0 eeddaabc 5533aa12 0 0 eeddaabd 5533aa13 0
D 0 0 3 80000001 2f 2 80000000 78880703 3d600300 3d600400 3d600600 3d600400 100316f0 80000000 3 3d601000 3d600600 0 0 0 55000011 0 0 0 55000012 0 0 0 55000013 32 1 3d606100 3d600400 3d600400 13579ace 1 3d606110 3d600400 3d600400 78880701 1 3d606120 3d600400 3d600400 78880702 2 3d606108 3d600600 3d600400 78880703 2 3d606100 3d600600 3d600400 78880703 2 3d606110 3d600600 3d600400 78880703 2 3d606128 3d600600 3d600400 78880703 2 3d606120 3d600600 3d600400 78880703 3 3d601000 3d600600 3d600400 78880703 3 3d600400 3d600600 3d600400 78880703
D 0 0 3 ffffffff 0 0 fffffffe 13579ace 3d600200 3d600600 3d600400 3d600400 100316f0 fffffffe 3 3d601000 3d600600 0 0 eeddaabb 5533aa11 0 0 eeddaabc 5533aa12 0 0 eeddaabd 5533aa13 a 3 3d601000 3d600600 3d600400 13579ace 3 3d600400 3d600600 3d600400 13579ace
D 0 1 0 7fffffff 0 0 7ffffffe 13579ace 3d600200 3d600580 3d600400 3d600400 44445555 7ffffffe 0 0 3d600600 0
D 0 1 1 7fffffff 0 0 7ffffffe 13579ace 3d600200 3d600580 3d600400 3d600400 44445555 7ffffffe 1 3d601000 3d600600 0 0 eeddaabb 5533aa11 0
D 0 1 3 0 2a 0 ffffffff 78880701 3d600200 3d600580 3d600400 3d600600 100316f0 ffffffff 3 3d601000 3d600600 0 0 eeddaabb 5533aa11 0 0 0 55000012 0 0 eeddaabd 5533aa13 1e 1 3d606110 3d600580 3d600400 13579ace 2 3d606108 3d600580 3d600600 78880701 2 3d606110 3d600580 3d600600 78880701 2 3d606128 3d600580 3d600600 78880701 3 3d601000 3d600580 3d600600 78880701 3 3d600400 3d600580 3d600600 78880701
D 0 1 3 1 2f 0 0 78880703 3d600200 3d600580 3d600400 3d600600 100316f0 0 3 3d601000 3d600600 0 0 0 55000011 0 0 0 55000012 0 0 0 55000013 32 1 3d606100 3d600580 3d600400 13579ace 1 3d606110 3d600580 3d600400 78880701 1 3d606120 3d600580 3d600400 78880702 2 3d606108 3d600580 3d600600 78880703 2 3d606100 3d600580 3d600600 78880703 2 3d606110 3d600580 3d600600 78880703 2 3d606128 3d600580 3d600600 78880703 2 3d606120 3d600580 3d600600 78880703 3 3d601000 3d600580 3d600600 78880703 3 3d600400 3d600580 3d600600 78880703
D 0 1 3 80000000 0 0 7fffffff 13579ace 3d600200 3d600580 3d600400 3d600400 44445555 7fffffff 3 3d601000 3d600600 0 0 eeddaabb 5533aa11 0 0 eeddaabc 5533aa12 0 0 eeddaabd 5533aa13 0
D 0 2 1 80000001 8 1 80000000 13579ace 3d600200 3d600500 3d600400 3d600600 100316f0 80000000 1 3d601000 3d600600 0 0 eeddaabb 5533aa11 0 3d606138 eeddaabb 5533aa11 f 2 3d606108 3d600500 3d600600 13579ace 3 3d601000 3d600500 3d600600 13579ace 3 3d600400 3d600500 3d600600 13579ace
D 0 2 3 0 2f 1 ffffffff 78880703 3d600200 3d600500 3d600400 3d600600 100316f0 ffffffff 3 3d602000 3d600600 3d606100 3d606108 0 55000011 3d606110 0 0 55000012 3d606120 3d606128 0 55000013 0 0 eeddaabb 5533aa11 0 0 eeddaabc 5533aa12 0 0 eeddaabd 5533aa13 32 1 3d606100 3d600500 3d600400 13579ace 1 3d606110 3d600500 3d600400 78880701 1 3d606120 3d600500 3d600400 78880702 2 3d606138 3d600500 3d600600 78880703 2 3d606130 3d600500 3d600600 78880703 2 3d606140 3d600500 3d600600 78880703 2 3d606158 3d600500 3d600600 78880703 2 3d606150 3d600500 3d600600 78880703 3 3d602000 3d600500 3d600600 78880703 3 3d600400 3d600500 3d600600 78880703
D 0 2 3 ffffffff 9 f fffffffe 88880701 3d600300 3d600500 3d600600 3d600400 100316f0 fffffffe 0 3d602000 3d600600 3d606100 3d606108 0 55000011 0 0 eeddaabc 5533aa12 0 0 eeddaabd 5533aa13 0 0 eeddaabb 5533aa11 0 0 eeddaabc 5533aa12 0 0 eeddaabd 5533aa13 19 1 3d606100 3d600500 3d600400 13579ace 2 3d606138 3d600600 3d600400 88880701 2 3d606130 3d600600 3d600400 88880701 3 3d602000 3d600600 3d600400 88880701 3 3d600400 3d600600 3d600400 88880701
D 0 3 1 ffffffff 0 1 fffffffe 13579ace 3d600200 3d600500 3d600400 0 100316f0 fffffffe 1 3d601000 0 0 0 eeddaabb 5533aa11 0 0 eeddaabb 5533aa11 a 3 3d601000 3d600500 0 13579ace 3 3d600400 3d600500 0 13579ace
D 0 3 3 80000001 8 1 80000000 13579ace 3d600200 3d600500 3d600400 0 100316f0 80000000 3 3d601000 0 0 0 eeddaabb 5533aa11 0 0 eeddaabc 5533aa12 0 0 eeddaabd 5533aa13 0 3d606138 eeddaabb 5533aa11 0 0 eeddaabc 5533aa12 0 0 eeddaabd 5533aa13 f 2 3d606108 3d600500 0 13579ace 3 3d601000 3d600500 0 13579ace 3 3d600400 3d600500 0 13579ace
D 1 0 1 1 1 f 1001 88880701 3d600300 3d600400 3d600600 3d600400 100316f0 1 0 3d602000 3d600600 3d606100 0 0 55000011 0 0 eeddaabb 5533aa11 f 1 3d606100 3d600400 3d600400 13579ace 2 3d606130 3d600600 3d600400 88880701 3 3d602000 3d600600 3d600400 88880701
D 1 0 1 1 8 0 1001 13579ace 3d600200 3d600600 3d600400 3d600400 100316f0 1 1 3d601000 3d600600 0 0 eeddaabb 5533aa11 a 2 3d606108 3d600600 3d600400 13579ace 3 3d601000 3d600600 3d600400 13579ace
D 1 0 3 1 1 0 1001 78880701 3d600200 3d600600 3d600400 3d600400 100316f0 1 3 3d601000 3d600600 0 0 0 55000011 0 0 eeddaabc 5533aa12 0 0 eeddaabd 5533aa13 f 1 3d606100 3d600400 3d600400 13579ace 2 3d606100 3d600600 3d600400 78880701 3 3d601000 3d600600 3d600400 78880701
D 1 0 3 1 3f 0 1001 78880703 3d600200 3d600600 3d600400 3d600400 100316f0 1 3 3d601000 3d600600 0 0 0 55000011 0 0 0 55000012 0 0 0 55000013 32 1 3d606100 3d600400 3d600400 13579ace 1 3d606110 3d600400 3d600400 78880701 1 3d606120 3d600400 3d600400 78880702 2 3d606108 3d600600 3d600400 78880703 2 3d606100 3d600600 3d600400 78880703 2 3d606118 3d600600 3d600400 78880703 2 3d606110 3d600600 3d600400 78880703 2 3d606128 3d600600 3d600400 78880703 2 3d606120 3d600600 3d600400 78880703 3 3d601000 3d600600 3d600400 78880703
D 1 1 3 1 9 4 1001 78880701 3d600200 3d600580 3d600400 3d600600 100316f0 1 0 3d601000 3d600600 0 0 0 55000011 0 0 eeddaabc 5533aa12 0 0 eeddaabd 5533aa13 14 1 3d606100 3d600580 3d600400 13579ace 2 3d606108 3d600580 3d600600 78880701 2 3d606100 3d600580 3d600600 78880701 3 3d601000 3d600580 3d600600 78880701
D 1 2 1 1 8 0 1001 13579ace 3d600200 3d600500 3d600400 3d600600 100316f0 1 1 3d601000 3d600600 0 0 eeddaabb 5533aa11 a 2 3d606108 3d600500 3d600600 13579ace 3 3d601000 3d600500 3d600600 13579ace
D 1 3 1 1 9 f 1001 88880701 3d600300 3d600500 0 3d600400 100316f0 1 0 3d602000 0 3d606100 3d606108 0 55000011 0 0 eeddaabb 5533aa11 14 1 3d606100 3d600500 3d600400 13579ace 2 3d606138 0 3d600400 88880701 2 3d606130 0 3d600400 88880701 3 3d602000 0 3d600400 88880701
D 1 3 3 1 3f f 1001 88880703 3d600300 3d600500 0 3d600400 100316f0 1 0 3d602000 0 3d606100 3d606108 0 55000011 3d606110 3d606118 0 55000012 3d606120 3d606128 0 55000013 0 0 eeddaabb 5533aa11 0 0 eeddaabc 5533aa12 0 0 eeddaabd 5533aa13 32 1 3d606100 3d600500 3d600400 13579ace 1 3d606110 3d600400 3d600400 88880701 1 3d606120 3d600400 3d600400 88880702 2 3d606138 0 3d600400 88880703 2 3d606130 0 3d600400 88880703 2 3d606148 0 3d600400 88880703 2 3d606140 0 3d600400 88880703 2 3d606158 0 3d600400 88880703 2 3d606150 0 3d600400 88880703 3 3d602000 0 3d600400 88880703
D 1 3 ffffffff 1 0 0 0 13579ace 3d600200 3d600500 3d600400 0 100316f0 1 ffffffff 0 0 0
F 0 d9cd 0 70 100316f0 0 3d600580
F 1 d9dc 0 1c 100316f0 0 0
F 2 d9e5 0 1c 100316f0 0 3d600580
F 3 d998 0 0 100316f0 0 3d600580
"#;
