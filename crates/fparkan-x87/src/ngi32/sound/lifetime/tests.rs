use super::super::{EnumSound, SOUND_GUID};
use super::*;
use std::str::SplitWhitespace;

mod world;

const THIS: u32 = 0x33330000;
const WINDOW: u32 = 0x023805b8;
const DS: u32 = 0x11;
const PRIMARY: u32 = 0x22;
const LISTENER: u32 = 0x33;
const AUX: u32 = 0x44;
const NO_VOLUME: u32 = 0xbf800000;

#[derive(Default)]
struct CapturedSound {
    request: u32,
    mode: u32,
    phase: u32,
    out: bool,
    trace: Vec<u32>,
    mixer_kind: u32,
    mixer_step: u32,
    deleted: Option<SoundObject>,
}

impl CapturedSound {
    fn result(&self, stage: u32) -> u32 {
        if self.phase == stage {
            0x80000000 | stage
        } else if self.mode & 8 != 0 {
            0x70000000 | stage
        } else {
            0
        }
    }

    fn mixer_step(&mut self, id: u32, step: u32) {
        assert_eq!(id, 0);
        assert_eq!(self.mixer_step, step);
        self.mixer_step = (step + 1) % 5;
    }
}

impl SoundCom for CapturedSound {
    fn direct_sound_enumerate_a(
        &mut self,
        callback: u32,
        context: u32,
        _: &mut EnumSound<'_, Self>,
    ) -> u32 {
        assert_eq!((callback, context), (0x1000c230, WINDOW));
        self.trace.push(0x10);
        0x80000210
    }

    fn direct_sound_create(&mut self, guid: u32, out: &mut u32, outer: u32) -> u32 {
        let expected = if self.request & 0x20000 != 0 {
            SOUND_GUID
        } else {
            0
        };
        assert_eq!((guid, *out, outer), (expected, 0, 0));
        self.trace.push(0x11);
        if self.phase != 1 || self.out {
            *out = DS;
        }
        self.result(1)
    }

    fn get_foreground_window(&mut self) -> u32 {
        unreachable!("no GetForegroundWindow in the recorded lifetime cases")
    }

    fn get_desktop_window(&mut self) -> u32 {
        unreachable!("no GetDesktopWindow in the recorded lifetime cases")
    }

    fn sound_set_cooperative_level(&mut self, this: u32, window: u32, level: u32) -> u32 {
        assert_eq!((this, window, level), (DS, WINDOW, 2));
        self.trace.push(0x12);
        self.result(2)
    }

    fn sound_get_caps(&mut self, _this: u32, _caps: &mut [u32; 24]) -> u32 {
        unreachable!("the enumeration fixture has no callbacks")
    }

    fn sound_release(&mut self, this: u32) -> u32 {
        self.trace.push(match this {
            DS => 0x21,
            PRIMARY => 0x22,
            LISTENER => 0x23,
            _ => panic!("unexpected release {this:#x}"),
        });
        3
    }
}

impl SoundDeviceCom for CapturedSound {
    fn sound_create_buffer(
        &mut self,
        this: u32,
        desc: &[u32; 9],
        out: &mut u32,
        outer: u32,
    ) -> u32 {
        assert_eq!((this, *out, outer), (DS, 0, 0));
        let flags = if self.request & 0x10000 != 0 { 1 } else { 0x11 };
        assert_eq!(*desc, [0x24, flags, 0, 0, 0, 0, 0, 0, 0]);
        self.trace.extend([0x13, desc[1]]);
        if self.phase != 3 || self.out {
            *out = PRIMARY;
        }
        self.result(3)
    }

    fn primary_set_format(&mut self, this: u32, format: &[u8; 18]) -> u32 {
        assert_eq!(this, PRIMARY);
        let mut words = [0_u32; 5];
        for (word, bytes) in words[..4].iter_mut().zip(format[..16].chunks_exact(4)) {
            *word = u32::from_le_bytes(bytes.try_into().unwrap());
        }
        words[4] = u16::from_le_bytes(format[16..].try_into().unwrap()).into();
        let rate = if self.request & 0x100 != 0 {
            22050
        } else {
            44100
        };
        let bits = if self.request & 0x10 != 0 { 8 } else { 16 };
        let step = bits / 4;
        assert_eq!(words, [0x20001, rate, rate * step, bits << 16 | step, 0]);
        self.trace.push(0x14);
        self.trace.extend(words);
        self.result(4)
    }

    fn primary_query(&mut self, this: u32, iid: &[u32; 4], out: &mut u32) -> u32 {
        assert_eq!((this, *out), (PRIMARY, 0));
        assert_eq!(*iid, [0x279afa84, 0x11ce4981, 0x200021a5, 0x60e50baf]);
        self.trace.push(0x15);
        if self.phase != 5 || self.out {
            *out = LISTENER;
        }
        self.result(5)
    }

    fn primary_play(&mut self, this: u32, a: u32, b: u32, flags: u32) -> u32 {
        assert_eq!((this, a, b, flags), (PRIMARY, 0, 0, 1));
        self.trace.push(0x16);
        self.result(6)
    }

    fn sound_release_aux(&mut self, this: u32) -> u32 {
        assert_eq!(this, AUX);
        self.trace.push(0x24);
        1
    }
}

impl MixerCom for CapturedSound {
    fn mixer_get_num_devs(&mut self) -> u32 {
        self.mixer_step(0, 0);
        1
    }

    fn mixer_get_dev_caps_a(&mut self, id: u32, caps: &mut [u32; 12], size: u32) -> u32 {
        self.mixer_step(id, 1);
        assert_eq!(size, 48);
        assert_eq!(*caps, [0; 12]);
        0
    }

    fn mixer_get_line_info_a(&mut self, id: u32, line: &mut [u32; 42], flags: u32) -> u32 {
        self.mixer_step(id, 2);
        assert_eq!(flags, 3);
        assert_eq!(line[0], 0xa8);
        self.mixer_kind = match line[6] {
            0x1005 => 1,
            0x1008 => 2,
            component => panic!("unexpected mixer line component {component:#x}"),
        };
        line[3] = self.mixer_kind;
        0
    }

    fn mixer_get_line_controls_a(
        &mut self,
        id: u32,
        header: &[u32; 5],
        flags: u32,
        control: &mut [u32; 37],
    ) -> u32 {
        self.mixer_step(id, 3);
        assert_eq!(flags, 2);
        assert_eq!(*header, [0x18, self.mixer_kind, 0x50030001, 1, 0x94]);
        assert_eq!(*control, [0; 37]);
        control[1] = self.mixer_kind;
        control[25..27].copy_from_slice(&[0, 65535]);
        0
    }

    fn mixer_get_control_details_a(
        &mut self,
        id: u32,
        header: &[u32; 5],
        flags: u32,
        raw: &mut u32,
    ) -> u32 {
        self.mixer_step(id, 4);
        assert_eq!((flags, *raw), (0, 0));
        assert_eq!(*header, [0x18, self.mixer_kind, 1, 0, 4]);
        self.trace.push(0x40 + self.mixer_kind);
        *raw = 0x3333;
        0
    }

    fn mixer_set_control_details(
        &mut self,
        id: u32,
        header: &[u32; 5],
        flags: u32,
        raw: u32,
    ) -> u32 {
        self.mixer_step(id, 4);
        assert_eq!(flags, 0);
        assert_eq!(*header, [0x18, self.mixer_kind, 1, 0, 4]);
        self.trace.extend([0x50 + self.mixer_kind, raw]);
        0
    }
}

fn word(row: &mut SplitWhitespace<'_>) -> u32 {
    u32::from_str_radix(row.next().unwrap(), 16).unwrap()
}

fn events(row: &mut SplitWhitespace<'_>) -> Vec<u32> {
    let count = word(row);
    (0..count).map(|_| word(row)).collect()
}

fn output_stack(row: &mut SplitWhitespace<'_>) -> X87Stack {
    X87Stack {
        status: word(row) as u16,
        tags: word(row) as u16,
        st: std::array::from_fn(|_| {
            let text = row.next().unwrap();
            assert_eq!(text.len(), 20);
            std::array::from_fn(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        }),
    }
}

fn input_stack(depth: usize, flags: u16) -> X87Stack {
    assert!(depth <= 8);
    let top = (8 - depth) & 7;
    let mut stack = X87Stack::EMPTY;
    stack.status = flags | ((top as u16) << 11);
    for j in 0..depth {
        stack.tags &= !(3 << (((top + j) & 7) * 2));
        stack.st[j][7..].copy_from_slice(&[0x80, 0x31 + j as u8, 0x40]);
    }
    stack
}

fn initial_globals() -> Globals {
    Globals {
        hresult: 0x32143210,
        driver_ptr: 0x32001000,
        draw: 0x32002000,
        device: 0x32003000,
        window: 0x32004000,
    }
}

fn initial_data(mode: u32) -> CtorData {
    let mut data = CtorData {
        direct_sound: [
            if mode & 2 != 0 { 0x32005000 } else { 0 },
            if mode & 1 != 0 { 0x32005004 } else { 0 },
        ],
        ..CtorData::default()
    };
    data.dispatch[DISABLE_DSOUND] = if mode & 4 != 0 { 0x7777 } else { 0 };
    data
}

fn delete_block(heap: &mut Heap, com: &mut CapturedSound, this: u32, rva: u32) {
    assert_eq!((this, rva), (THIS, 0xc939));
    assert!(com.deleted.is_none());
    com.trace.push(0x31);
    com.deleted = Some(heap.blocks.remove(&this).unwrap().try_into().unwrap());
}

// GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
// s7m17-sound.cpp/.log, lifecycle beginning at 0xc3e0.
fn check_lifetime_vectors(text: &str) -> (usize, Option<usize>) {
    let mut count = 0;
    let mut reported = None;
    for (index, line) in text
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.is_empty())
    {
        let mut row = line.split_whitespace();
        let kind = row.next().unwrap();
        assert!(reported.is_none());
        if kind == "OK" {
            reported = Some(row.next().unwrap().parse().unwrap());
            assert!(row.next().is_none());
            continue;
        }
        assert_eq!(kind, "C");
        let [request, mode, phase, out, fail, extra, depth, sw, ok, hr, guid, actual_mode] =
            std::array::from_fn(|_| word(&mut row));
        let create_events = events(&mut row);
        let create_stack = output_stack(&mut row);
        let mut heap = Heap::default();
        let mut globals = initial_globals();
        let data = initial_data(mode);
        let mut sound = Sound {
            selected_3a584: SOUND_GUID,
            mode_3a590: 0x7142,
            ..Sound::default()
        };
        let mut stack = input_stack(depth as usize, sw as u16);
        let mut com = CapturedSound {
            request,
            mode,
            phase,
            out: out != 0,
            ..CapturedSound::default()
        };

        assert_eq!(get_sound_c200(&mut sound, |_, _| unreachable!()), 0);
        let answer = create_sound_c3e0(
            &mut com,
            &mut stack,
            &mut heap,
            &data,
            &mut globals,
            &mut sound,
            request,
            WINDOW,
            |heap, com, size, rva| {
                assert_eq!((size, rva), (0x88, 0xc5a5));
                assert!(heap.blocks.is_empty());
                com.trace.push(0x30);
                if fail != 0 {
                    return 0;
                }
                heap.blocks
                    .insert(THIS, (0..34).map(|i| 0xee000000 + i).collect());
                THIS
            },
            |_, _, _| unreachable!(),
        );
        let expected_globals = Globals {
            hresult: hr,
            ..initial_globals()
        };
        let mut expected = Sound {
            selected_3a584: SOUND_GUID * guid,
            mode_3a590: actual_mode,
            singleton_3a580: THIS * ok,
            ..Sound::default()
        };
        assert_eq!(answer, expected.singleton_3a580, "case {index} EAX");
        assert_eq!(sound, expected, "case {index} sound");
        assert_eq!(globals, expected_globals, "case {index} globals");
        assert_eq!(stack, create_stack, "case {index} create x87");
        assert_eq!(
            std::mem::take(&mut com.trace),
            create_events,
            "case {index} create events"
        );
        assert_eq!(com.mixer_step, 0);

        if ok != 0 {
            let expected_object: SoundObject = std::array::from_fn(|_| word(&mut row));
            let delete_events = events(&mut row);
            let delete_stack = output_stack(&mut row);
            let deleted: SoundObject = std::array::from_fn(|_| word(&mut row));
            assert_eq!(
                heap.blocks[&THIS], expected_object,
                "case {index} created words"
            );
            assert_eq!(
                get_sound_c200(&mut sound, |_, addr| add_ref_c910(&mut heap, addr)),
                THIS
            );
            assert_eq!(heap.word(THIS + 0x50, 0xc918), 2);
            assert_eq!(
                create_sound_c3e0(
                    &mut com,
                    &mut stack,
                    &mut heap,
                    &data,
                    &mut globals,
                    &mut sound,
                    !request,
                    !WINDOW,
                    |_, _, _, _| unreachable!(),
                    |_, heap, addr| add_ref_c910(heap, addr)
                ),
                THIS
            );
            assert_eq!(heap.word(THIS + 0x50, 0xc918), 3);
            assert_eq!(sound, expected);
            assert_eq!(globals, expected_globals);
            assert_eq!(stack, create_stack);
            assert!(com.trace.is_empty());
            for (bit, offset, value) in [(1, 0x78, AUX), (2, 0x80, NO_VOLUME), (4, 0x84, NO_VOLUME)]
            {
                if extra & bit != 0 {
                    heap.set_word(THIS + offset, value, 0);
                }
            }
            if extra & 8 != 0 {
                let mut refs = Vec::new();
                let result = detach_c1e0(&mut sound, 0x56abcdef, |sound, this| {
                    let refs_left =
                        release_c920(&mut com, &mut stack, &mut heap, sound, this, delete_block);
                    refs.push(refs_left);
                    refs_left
                });
                assert_eq!(refs, [2, 1, 0]);
                assert_eq!(result, 0);
            } else {
                for refs in [2, 1, 0] {
                    assert_eq!(
                        release_c920(
                            &mut com,
                            &mut stack,
                            &mut heap,
                            &mut sound,
                            THIS,
                            delete_block
                        ),
                        refs
                    );
                    if refs != 0 {
                        assert!(com.trace.is_empty());
                        assert!(com.deleted.is_none());
                    }
                }
            }
            assert_eq!(com.deleted, Some(deleted), "case {index} deleted words");
            assert_eq!(com.trace, delete_events, "case {index} delete events");
            assert_eq!(com.mixer_step, 0);
            assert_eq!(stack, delete_stack, "case {index} destroy x87");
            expected.singleton_3a580 = 0;
            assert_eq!(sound, expected);
            assert_eq!(globals, expected_globals);
            assert_eq!(get_sound_c200(&mut sound, |_, _| unreachable!()), 0);
        }
        assert!(heap.blocks.is_empty());
        assert!(row.next().is_none(), "case {index} trailing words");
        count += 1;
    }
    (count, reported)
}

#[test]
fn sound_lifetime_matches_original_vectors() {
    assert_eq!(check_lifetime_vectors(SMALL), (31, None));
}

#[test]
#[ignore = "requires the original GOG Ngi32 sound lifetime vector table"]
fn sound_lifetime_matches_original_full() {
    let path = std::env::var_os("FPARKAN_S7M17_SOUND").expect("FPARKAN_S7M17_SOUND");
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(check_lifetime_vectors(&text), (1360, Some(1360)));
}

#[test]
fn sound_reference_counts_and_deletions_match_native() {
    let mut counts = [0; 3];
    for line in REFS.lines() {
        let mut row = line.split_whitespace();
        let kind = row.next().unwrap();
        let mut com = CapturedSound::default();
        let mut heap = Heap::default();
        let mut globals = initial_globals();
        let mut sound = Sound {
            singleton_3a580: THIS,
            ..Sound::default()
        };
        let mut stack = X87Stack::EMPTY;
        match kind {
            "A" => {
                let [replace, read, created, times, detached, empty] =
                    std::array::from_fn(|_| word(&mut row));
                let mut adds = 0;
                assert_eq!(
                    get_sound_c200(&mut sound, |sound, address| {
                        assert_eq!(address, THIS);
                        adds += 1;
                        sound.singleton_3a580 = replace;
                        0x78902120
                    }),
                    read
                );
                sound.singleton_3a580 = THIS;
                assert_eq!(
                    create_sound_c3e0(
                        &mut com,
                        &mut stack,
                        &mut heap,
                        &CtorData::default(),
                        &mut globals,
                        &mut sound,
                        0x120,
                        0,
                        |_, _, _, _| unreachable!(),
                        |sound, _, address| {
                            assert_eq!(address, THIS);
                            adds += 1;
                            sound.singleton_3a580 = replace;
                            0x78902120
                        },
                    ),
                    created
                );
                assert_eq!(adds, 2);
                assert_eq!(sound.singleton_3a580, replace);
                assert!(com.trace.is_empty());
                sound.singleton_3a580 = THIS;
                let mut releases = 0;
                let result = detach_c1e0(&mut sound, 0x56abcdef, |sound, address| {
                    assert_eq!(address, THIS);
                    releases += 1;
                    if releases == 3 {
                        sound.singleton_3a580 = 0;
                    }
                    0x98abcd00 | releases
                });
                assert_eq!(result, detached);
                assert_eq!(releases, times);
                assert_eq!(get_sound_c200(&mut sound, |_, _| unreachable!()), 0);
                assert_eq!(
                    detach_c1e0(&mut sound, 0x76fe0908, |_, _| unreachable!()),
                    empty
                );
                counts[0] += 1;
            }
            "R" => {
                let [initial, added, released, freed] = std::array::from_fn(|_| word(&mut row));
                let trace = events(&mut row);
                let mut obj: SoundObject = [0; 34];
                obj[0] = SOUND_VTABLE;
                obj[0x50 / 4] = initial;
                obj[0x80 / 4] = NO_VOLUME;
                obj[0x84 / 4] = NO_VOLUME;
                heap.blocks.insert(THIS, obj.to_vec());
                assert_eq!(add_ref_c910(&mut heap, THIS), added);
                let mut expected = obj;
                expected[0x50 / 4] = added;
                assert_eq!(heap.blocks[&THIS], expected);
                heap.blocks.insert(THIS, obj.to_vec());
                assert_eq!(
                    release_c920(
                        &mut com,
                        &mut stack,
                        &mut heap,
                        &mut sound,
                        THIS,
                        delete_block
                    ),
                    released
                );
                expected[0x50 / 4] = released;
                assert_eq!(com.trace, trace);
                if freed != 0 {
                    assert_eq!(com.deleted, Some(expected));
                    assert!(heap.blocks.is_empty());
                    assert_eq!(sound.singleton_3a580, 0);
                } else {
                    assert_eq!(heap.blocks[&THIS], expected);
                    assert_eq!(sound.singleton_3a580, THIS);
                }
                assert_eq!(stack, X87Stack::EMPTY);
                counts[1] += 1;
            }
            "D" => {
                let mask = word(&mut row);
                let eax = word(&mut row);
                let trace = events(&mut row);
                let mut obj: SoundObject = [0; 34];
                obj[0] = 0x18644;
                for (bit, offset, address) in [
                    (1, 4, DS),
                    (2, 8, PRIMARY),
                    (4, 0xc, LISTENER),
                    (8, 0x78, AUX),
                ] {
                    if mask & bit != 0 {
                        obj[offset / 4] = address;
                    }
                }
                obj[0x80 / 4] = if mask & 16 != 0 {
                    0x3f000000
                } else {
                    NO_VOLUME
                };
                obj[0x84 / 4] = if mask & 32 != 0 {
                    0x3f400000
                } else {
                    NO_VOLUME
                };
                let mut expected = obj;
                expected[0] = SOUND_VTABLE;
                expected[1..4].fill(0);
                expected[0x78 / 4] = 0;
                assert_eq!(
                    destroy_c730(&mut com, &mut stack, &mut obj),
                    eax,
                    "mask {mask:02x}"
                );
                assert_eq!(obj, expected, "mask {mask:02x} words");
                assert_eq!(com.trace, trace, "mask {mask:02x} events");
                assert_eq!(com.mixer_step, 0);
                counts[2] += 1;
            }
            "OK" => {
                assert_eq!(row.next(), Some("74"));
                assert_eq!(counts, [2, 8, 64]);
            }
            _ => panic!("unexpected vector: {line}"),
        }
        assert!(row.next().is_none(), "{line}");
    }
    assert_eq!(counts, [2, 8, 64]);
}

#[test]
fn sound_constructor_skips_the_volume_word_at_wrapped_zero_address() {
    // The two NULL checks are unreachable for a live Win32 heap allocation.
    // Supply a synthetic address that wraps the corresponding word to zero.
    for (this, volumes, event) in [
        (0xffffff80, [NO_VOLUME, 0x3e4ccccd], 0x41),
        (0xffffff7c, [0x3e4ccccd, NO_VOLUME], 0x42),
    ] {
        let mut com = CapturedSound::default();
        let mut stack = X87Stack::EMPTY;
        let mut obj = [0; 34];
        assert_eq!(
            construct_c5f0(
                &mut com,
                &mut stack,
                &mut initial_globals(),
                &mut Sound::default(),
                this,
                &mut obj,
                [0, 0, 0, 0, WINDOW]
            ),
            this
        );
        assert_eq!(obj[0x80 / 4..], volumes);
        assert_eq!(com.trace, [event]);
    }
}

#[test]
fn sound_create_enumerates_even_when_capabilities_are_cached() {
    let mut com = CapturedSound::default();
    let mut globals = initial_globals();
    let mut sound = Sound {
        flags_3a58c: 0x10032,
        ..Sound::default()
    };
    let expected = sound;
    let mut stack = X87Stack::EMPTY;
    let mut heap = Heap::default();
    let eax = create_sound_c3e0(
        &mut com,
        &mut stack,
        &mut heap,
        &initial_data(1),
        &mut globals,
        &mut sound,
        0,
        WINDOW,
        |_, com, size, rva| {
            assert_eq!((size, rva), (0x88, 0xc5a5));
            com.trace.push(0x30);
            0
        },
        |_, _, _| unreachable!(),
    );
    assert_eq!(eax, 0);
    assert_eq!(sound, expected);
    assert_eq!(globals.hresult, 0x80000210);
    assert_eq!(com.trace, [0x10, 0x30]);
}

// Literal selected C rows from s7m17-sound.log and all A/R/D rows from
// s7m17-refs.log, which also gives the integer mixer writes for destruction.
const SMALL: &str = r#"C 120 0 0 0 0 0 0 120 1 32143210 0 0 3 30 42 41 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 5 52 3333 51 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd
C 120 0 0 0 1 0 0 120 0 32143210 0 7142 1 30 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000
C 120 1 0 0 0 0 0 120 1 80000210 0 0 4 10 30 42 41 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 5 52 3333 51 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd
C 120 2 0 0 0 0 0 120 1 00000000 0 0 e 11 12 13 11 14 20001 5622 15888 100004 0 15 30 42 41 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000011 00000022 00000033 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 8 23 22 21 52 3333 51 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd
C 120 3 0 0 0 0 0 120 1 00000000 0 0 f 10 11 12 13 11 14 20001 5622 15888 100004 0 15 30 42 41 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000011 00000022 00000033 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 8 23 22 21 52 3333 51 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd
C 120 3 0 0 1 0 0 120 0 00000000 0 7142 d 10 11 12 13 11 14 20001 5622 15888 100004 0 15 30 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000
C 351131 3 0 0 0 0 0 120 1 00000000 0 1 f 10 11 12 13 1 14 20001 5622 ac44 80002 0 30 16 42 41 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000011 00000022 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 bf800000 00000000 00000000 00000000 00000000 00000001 3e4ccccd 3e4ccccd 7 22 21 52 3333 51 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 bf800000 00000000 00000000 00000000 00000000 00000001 3e4ccccd 3e4ccccd
C 120 4 0 0 0 0 0 120 1 32143210 0 0 3 30 42 41 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 5 52 3333 51 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd
C 120 5 0 0 0 0 0 120 1 32143210 0 0 3 30 42 41 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 5 52 3333 51 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd
C 120 a 0 0 0 0 0 120 1 70000005 0 0 e 11 12 13 11 14 20001 5622 15888 100004 0 15 30 42 41 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000011 00000022 00000033 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 8 23 22 21 52 3333 51 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd
C 120 c 0 0 0 0 0 120 1 32143210 0 0 3 30 42 41 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 5 52 3333 51 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd
C 0 3 0 0 0 0 0 120 1 00000000 0 0 f 10 11 12 13 11 14 20001 ac44 2b110 100004 0 15 30 42 41 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000011 00000022 00000033 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 8 23 22 21 52 3333 51 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd
C 0 3 1 0 0 1 0 120 1 80000001 0 0 5 10 11 30 42 41 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 6 24 52 3333 51 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd
C 0 3 1 1 0 1 1 120 1 80000001 0 0 5 10 11 30 42 41 3920 3fff 00000000000000803140 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000011 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 7 21 24 52 3333 51 3333 31 3920 3fff 00000000000000803140 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd
C 0 3 2 0 0 2 0 120 1 80000002 0 0 7 10 11 12 21 30 42 41 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 3 51 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 bf800000 3e4ccccd
C 0 3 3 0 0 3 0 120 1 80000003 0 0 9 10 11 12 13 11 21 30 42 41 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 4 24 51 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 bf800000 3e4ccccd
C 0 3 3 1 0 3 1 120 1 80000003 0 0 9 10 11 12 13 11 21 30 42 41 3920 3fff 00000000000000803140 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000000 00000022 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 5 22 24 51 3333 31 3920 3fff 00000000000000803140 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 bf800000 3e4ccccd
C 0 3 4 0 0 4 0 120 1 80000004 0 0 10 10 11 12 13 11 14 20001 ac44 2b110 100004 0 22 21 30 42 41 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 3 52 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd bf800000
C 0 3 5 0 0 5 0 120 1 80000005 0 0 11 10 11 12 13 11 14 20001 ac44 2b110 100004 0 15 22 21 30 42 41 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 4 24 52 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd bf800000
C 0 3 5 1 0 5 1 120 1 80000005 0 0 11 10 11 12 13 11 14 20001 ac44 2b110 100004 0 15 22 21 30 42 41 3920 3fff 00000000000000803140 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000000 00000000 00000033 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 5 23 24 52 3333 31 3920 3fff 00000000000000803140 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd bf800000
C 0 3 6 0 0 6 0 120 1 00000000 0 0 f 10 11 12 13 11 14 20001 ac44 2b110 100004 0 15 30 42 41 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000011 00000022 00000033 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 4 23 22 21 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 bf800000 bf800000
C 1000 3 6 0 0 e 8 120 1 80000006 0 0 10 10 11 12 13 11 14 20001 ac44 2b110 100004 0 15 30 16 42 41 0161 f000 00000000000000803140 00000000000000803240 00000000000000803340 00000000000000803440 00000000000000803540 00000000000000803640 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000011 00000022 00000033 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 ffc00000 00000000 00000000 00000000 00000000 00000000 ffc00000 3e4ccccd 4 23 22 21 31 0161 f000 00000000000000803140 00000000000000803240 00000000000000803340 00000000000000803440 00000000000000803540 00000000000000803640 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 ffc00000 00000000 00000000 00000000 00000000 00000000 bf800000 bf800000
C 10100 3 4 0 0 8 2 120 1 80000004 0 0 e 10 11 12 13 1 14 20001 5622 15888 100004 0 30 42 41 3120 0fff 00000000000000803140 00000000000000803240 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000011 00000022 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000001 3e4ccccd 3e4ccccd 7 22 21 52 3333 51 3333 31 3120 0fff 00000000000000803140 00000000000000803240 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000001 3e4ccccd 3e4ccccd
C 130100 3 4 0 0 8 8 120 1 80000004 1 1 e 10 11 12 13 1 14 20001 5622 15888 100004 0 30 42 41 0161 f000 00000000000000803140 00000000000000803240 00000000000000803340 00000000000000803440 00000000000000803540 00000000000000803640 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000011 00000022 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 ffc00000 00000000 00000000 00000000 00000000 00000001 ffc00000 3e4ccccd 7 22 21 52 80000000 51 3333 31 0161 f000 00000000000000803140 00000000000000803240 00000000000000803340 00000000000000803440 00000000000000803540 00000000000000803640 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 ffc00000 00000000 00000000 00000000 00000000 00000001 ffc00000 3e4ccccd
C 131111 3 6 0 0 5 1 473f 1 80000006 1 1 f 10 11 12 13 1 14 20001 5622 ac44 80002 0 30 16 42 41 7d3f 3fff 00000000000000803140 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000011 00000022 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 bf800000 00000000 00000000 00000000 00000000 00000001 3e4ccccd 3e4ccccd 6 22 21 24 52 3333 31 393f 3fff 00000000000000803140 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 bf800000 00000000 00000000 00000000 00000000 00000001 3e4ccccd bf800000
C 120 b 0 0 0 0 0 0 1 70000005 0 0 f 10 11 12 13 11 14 20001 5622 15888 100004 0 15 30 42 41 0020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000011 00000022 00000033 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 8 23 22 21 52 3333 51 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd
C 120 b 0 0 0 f 0 0 1 70000005 0 0 f 10 11 12 13 11 14 20001 5622 15888 100004 0 15 30 42 41 0020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000011 00000022 00000033 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 5 23 22 21 24 31 0020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 bf800000 bf800000
C 100000 b 0 0 0 0 0 0 1 70000005 0 1 f 10 11 12 13 11 14 20001 ac44 2b110 100004 0 15 30 42 41 0020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000011 00000022 00000033 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 8 23 22 21 52 3333 51 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd
C 200000 b 0 0 0 0 0 0 1 70000005 0 2 f 10 11 12 13 11 14 20001 ac44 2b110 100004 0 15 30 42 41 0020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000011 00000022 00000033 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 8 23 22 21 52 3333 51 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd
C 300000 b 0 0 0 0 0 0 1 70000005 0 1 f 10 11 12 13 11 14 20001 ac44 2b110 100004 0 15 30 42 41 0020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000011 00000022 00000033 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd 8 23 22 21 52 3333 51 3333 31 0120 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 000000000000cccc0c40 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 3f800000 00000000 00000000 00000000 00000000 00000000 3e4ccccd 3e4ccccd
C ffffffff b 0 0 0 f 0 0 1 70000006 1 1 f 10 11 12 13 1 14 20001 5622 ac44 80002 0 30 16 42 41 0020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000011 00000022 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000001 3f800000 00000000 00000000 00000000 023805b8 bf800000 00000000 00000000 00000000 00000000 00000001 3e4ccccd 3e4ccccd 4 22 21 24 31 0020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f 0000000000cdccccfc3f 100316b8 00000000 00000000 00000000 ee000004 ee000005 ee000006 ee000007 ee000008 ee000009 ee00000a ee00000b ee00000c ee00000d ee00000e ee00000f ee000010 ee000011 ee000012 ee000013 00000000 3f800000 00000000 00000000 00000000 023805b8 bf800000 00000000 00000000 00000000 00000000 00000001 bf800000 bf800000
"#;

const REFS: &str = r#"A 00000000 00000000 33330000 3 98abcd03 76fe0908
A 78563412 78563412 33330000 3 98abcd03 76fe0908
R 00000000 00000001 ffffffff 1 1 31
R 00000001 00000002 00000000 1 1 31
R 00000002 00000003 00000001 0 0
R 00000003 00000004 00000002 0 0
R 7fffffff 80000000 7ffffffe 0 0
R 80000000 80000001 7fffffff 0 0
R 80000001 80000002 80000000 1 1 31
R ffffffff 00000000 fffffffe 1 1 31
D 00 bf800000 0
D 01 bf800000 1 21
D 02 bf800000 1 22
D 03 bf800000 2 22 21
D 04 bf800000 1 23
D 05 bf800000 2 23 21
D 06 bf800000 2 23 22
D 07 bf800000 3 23 22 21
D 08 bf800000 1 24
D 09 bf800000 2 21 24
D 0a bf800000 2 22 24
D 0b bf800000 3 22 21 24
D 0c bf800000 2 23 24
D 0d bf800000 3 23 21 24
D 0e bf800000 3 23 22 24
D 0f bf800000 4 23 22 21 24
D 10 bf800000 2 52 8000
D 11 bf800000 3 21 52 8000
D 12 bf800000 3 22 52 8000
D 13 bf800000 4 22 21 52 8000
D 14 bf800000 3 23 52 8000
D 15 bf800000 4 23 21 52 8000
D 16 bf800000 4 23 22 52 8000
D 17 bf800000 5 23 22 21 52 8000
D 18 bf800000 3 24 52 8000
D 19 bf800000 4 21 24 52 8000
D 1a bf800000 4 22 24 52 8000
D 1b bf800000 5 22 21 24 52 8000
D 1c bf800000 4 23 24 52 8000
D 1d bf800000 5 23 21 24 52 8000
D 1e bf800000 5 23 22 24 52 8000
D 1f bf800000 6 23 22 21 24 52 8000
D 20 00000001 2 51 bfff
D 21 00000001 3 21 51 bfff
D 22 00000001 3 22 51 bfff
D 23 00000001 4 22 21 51 bfff
D 24 00000001 3 23 51 bfff
D 25 00000001 4 23 21 51 bfff
D 26 00000001 4 23 22 51 bfff
D 27 00000001 5 23 22 21 51 bfff
D 28 00000001 3 24 51 bfff
D 29 00000001 4 21 24 51 bfff
D 2a 00000001 4 22 24 51 bfff
D 2b 00000001 5 22 21 24 51 bfff
D 2c 00000001 4 23 24 51 bfff
D 2d 00000001 5 23 21 24 51 bfff
D 2e 00000001 5 23 22 24 51 bfff
D 2f 00000001 6 23 22 21 24 51 bfff
D 30 00000001 4 52 8000 51 bfff
D 31 00000001 5 21 52 8000 51 bfff
D 32 00000001 5 22 52 8000 51 bfff
D 33 00000001 6 22 21 52 8000 51 bfff
D 34 00000001 5 23 52 8000 51 bfff
D 35 00000001 6 23 21 52 8000 51 bfff
D 36 00000001 6 23 22 52 8000 51 bfff
D 37 00000001 7 23 22 21 52 8000 51 bfff
D 38 00000001 5 24 52 8000 51 bfff
D 39 00000001 6 21 24 52 8000 51 bfff
D 3a 00000001 6 22 24 52 8000 51 bfff
D 3b 00000001 7 22 21 24 52 8000 51 bfff
D 3c 00000001 6 23 24 52 8000 51 bfff
D 3d 00000001 7 23 21 24 52 8000 51 bfff
D 3e 00000001 7 23 22 24 52 8000 51 bfff
D 3f 00000001 8 23 22 21 24 52 8000 51 bfff
OK 74
"#;
