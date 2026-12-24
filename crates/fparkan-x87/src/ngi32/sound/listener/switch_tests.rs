use std::cell::RefCell;

use super::*;

const BASE: u32 = 0x3e100000;
const DEVICE: u32 = BASE + 0x200;
const OTHER_DEVICE: u32 = BASE + 0x300;
const GROUP: u32 = BASE + 0x400;
const BUFFER: u32 = BASE + 0x1000;
const LISTENER: u32 = BASE + 0x2000;
const INTERFACE_TABLE: u32 = BASE + 0x2100;
const INTERFACE: u32 = BASE + 0x2200;

fn check_switch(input: &str, full: bool) {
    let mut count = 0;
    let mut total = None;
    for (index, row) in input.lines().filter(|row| !row.is_empty()).enumerate() {
        let mut fields = row.split_whitespace();
        let kind = fields.next().unwrap();
        if kind == "OK" {
            total = Some(fields.next().unwrap().parse::<usize>().unwrap());
            assert_eq!(fields.next(), None);
            continue;
        }
        assert_eq!(kind, "K");
        let words: Vec<_> = fields
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        let [mode, selection, layout, mask, options, eax, hresult, singleton, listener, first_next, trace_len, trace @ ..] =
            words.as_slice()
        else {
            panic!("short switch row {index}: {row}");
        };
        assert_eq!(*trace_len as usize, trace.len(), "switch row {index}");

        let mut heap = Heap::default();
        heap.blocks.insert(BASE, vec![0; 0x10000 / 4]);
        let old = if *selection < 3 { 0 } else { 0xab12cdef };
        let arg = match selection {
            0 | 3 => 0,
            4 => old,
            _ => 0x331199aa,
        };
        heap.set_word(
            DEVICE + 0xc,
            if *selection == 1 || mode & 2 != 0 {
                0
            } else {
                LISTENER
            },
            0,
        );
        heap.set_word(DEVICE + 0x58, old, 0);
        heap.set_word(DEVICE + 0x70, if *layout == 0 { 0 } else { GROUP }, 0);
        heap.set_word(DEVICE + 0x7c, if mode & 1 == 0 { 0 } else { 0x80 }, 0);
        heap.set_word(OTHER_DEVICE + 0x7c, if mode & 1 == 0 { 0x80 } else { 0 }, 0);
        heap.set_word(LISTENER, INTERFACE_TABLE + 0x60, 0);
        let first_count = match layout {
            1 => 0,
            2 => 0xffffffff,
            3 => 1,
            _ => 3,
        };
        for (j, (count, first_buffer)) in [(first_count, 0), (2, 3), (1, 5)].into_iter().enumerate()
        {
            let group = GROUP + j as u32 * 0x80;
            let next = if (*layout >= 5 && j == 0) || (*layout == 6 && j == 1) {
                group + 0x80
            } else {
                0
            };
            heap.set_word(group + 0xc, count, 0);
            heap.set_word(group + 0x14, BUFFER + first_buffer * 0x88, 0);
            heap.set_word(group + 0x1c, next, 0);
        }
        for j in 0..6 {
            let buffer = BUFFER + j * 0x88;
            let interface = INTERFACE + 16 * j;
            heap.set_word(interface, INTERFACE_TABLE, 0);
            heap.set_word(interface + 8, INTERFACE_TABLE, 0);
            heap.set_word(buffer, if mask & (1 << j) == 0 { 0 } else { interface }, 0);
            heap.set_word(
                buffer + 4,
                if mask & (1 << (6 + j)) == 0 {
                    0
                } else {
                    interface + 8
                },
                0,
            );
            heap.set_word(buffer + 0x74, 0xf123c456 + j, 0);
            heap.set_word(buffer + 0x3c, 0x7f802230 + j, 0);
        }

        let mut sound = Sound {
            singleton_3a580: DEVICE,
            ..Sound::default()
        };
        let mut globals = Globals {
            hresult: 0x123400ff,
            driver_ptr: 0,
            draw: 0,
            device: 0,
            window: 0,
        };
        let commands = RefCell::new(Vec::new());
        let record = |heap: &mut Heap, sound: &mut Sound, kind, object, value| {
            assert_eq!(heap.word(DEVICE + 0x58, 0), arg, "switch row {index}");
            let mut commands = commands.borrow_mut();
            commands.extend_from_slice(&[kind, object, value]);
            let call = commands.len() as u32 / 3;
            if call == 1 {
                if options & 1 != 0 {
                    sound.singleton_3a580 = OTHER_DEVICE;
                }
                if options & 2 != 0 {
                    heap.set_word(DEVICE + 0xc, LISTENER, 0);
                }
                if options & 4 != 0 {
                    heap.set_word(GROUP + 0x1c, BASE + 0x500, 0);
                }
            }
            let result = if options & 8 != 0 {
                0x82734780
            } else {
                0x52734af0
            };
            result + call
        };
        let result = select_listener_ccd0(
            &mut heap,
            &mut sound,
            &mut globals,
            DEVICE,
            arg,
            |heap, sound, id, level| {
                assert!(
                    (INTERFACE..INTERFACE + 0x60).contains(&id),
                    "switch row {index}"
                );
                record(heap, sound, 1, id, level)
            },
            |heap, sound, id, distance, apply| {
                assert!(
                    (INTERFACE + 8..INTERFACE + 0x60).contains(&id),
                    "switch row {index}"
                );
                assert_eq!(apply, 1, "switch row {index}");
                record(heap, sound, 2, id, distance)
            },
            |heap, sound, id| {
                assert_eq!(id, LISTENER, "switch row {index}");
                record(heap, sound, 3, id, 0)
            },
        );
        assert_eq!(heap.word(DEVICE + 0x58, 0), arg, "switch row {index}");
        assert_eq!(
            [
                result,
                globals.hresult,
                sound.singleton_3a580,
                heap.word(DEVICE + 0xc, 0),
                heap.word(GROUP + 0x1c, 0)
            ],
            [*eax, *hresult, *singleton, *listener, *first_next],
            "switch row {index}: {row}"
        );
        assert_eq!(&*commands.borrow(), trace, "switch row {index}: {row}");
        count += 1;
    }
    if full {
        assert_eq!((count, total), (10080, Some(10080)));
    } else {
        assert_eq!(count, 33);
    }
}

#[test]
fn listener_switch_matches_original() {
    check_switch(SWITCH_VECTORS, false);
}

#[test]
#[ignore = "requires the native s7m19-switch.log table"]
fn listener_matches_original_full_switch() {
    let path = std::env::var_os("FPARKAN_S7M19_SWITCH").expect("set FPARKAN_S7M19_SWITCH");
    check_switch(&std::fs::read_to_string(path).unwrap(), true);
}

// Rows from s7m19-switch.log, captured from the GOG Ngi32.dll.
const SWITCH_VECTORS: &str = r#"K 0 0 0 0 0 0 123400ff 3e100200 3e102000 0 0
K 0 1 0 0 0 331199aa 123400ff 3e100200 0 0 0
K 0 1 2 0 0 ffffff00 123400ff 3e100200 0 0 0
K 0 1 4 fff 2 52734af4 52734af4 3e100200 3e102000 0 c 2 3e102208 7f802230 2 3e102218 7f802231 2 3e102228 7f802232 3 3e102000 0
K 0 2 3 0 0 0 123400ff 3e100200 3e102000 0 0
K 0 2 3 fff 0 52734af2 52734af2 3e100200 3e102000 0 6 2 3e102208 7f802230 3 3e102000 0
K 0 2 4 aaa 0 52734af2 52734af2 3e100200 3e102000 0 6 2 3e102218 7f802231 3 3e102000 0
K 0 2 6 fff 0 52734af7 52734af7 3e100200 3e102000 3e100480 15 2 3e102208 7f802230 2 3e102218 7f802231 2 3e102228 7f802232 2 3e102238 7f802233 2 3e102248 7f802234 2 3e102258 7f802235 3 3e102000 0
K 0 2 6 fff f 82734785 82734785 3e100300 3e102000 3e100500 f 2 3e102208 7f802230 1 3e102210 f123c457 1 3e102220 f123c458 1 3e102250 f123c45b 3 3e102000 0
K 0 2 6 104 8 82734782 82734782 3e100200 3e102000 3e100480 6 2 3e102228 7f802232 3 3e102000 0
K 0 3 0 0 0 0 123400ff 3e100200 3e102000 0 0
K 0 3 1 0 0 0 123400ff 3e100200 3e102000 0 0
K 0 3 3 fff 0 52734af2 52734af2 3e100200 3e102000 0 6 2 3e102208 3b23d70a 3 3e102000 0
K 0 3 4 aaa 0 52734af2 52734af2 3e100200 3e102000 0 6 2 3e102218 3b23d70a 3 3e102000 0
K 0 3 6 fff 0 52734af7 52734af7 3e100200 3e102000 3e100480 15 2 3e102208 3b23d70a 2 3e102218 3b23d70a 2 3e102228 3b23d70a 2 3e102238 3b23d70a 2 3e102248 3b23d70a 2 3e102258 3b23d70a 3 3e102000 0
K 0 3 6 fff f 82734785 82734785 3e100300 3e102000 3e100500 f 2 3e102208 3b23d70a 1 3e102210 ffffd8f0 1 3e102220 ffffd8f0 1 3e102250 ffffd8f0 3 3e102000 0
K 0 5 6 fff 0 331199aa 123400ff 3e100200 3e102000 3e100480 0
K 1 2 1 0 0 0 123400ff 3e100200 3e102000 0 0
K 1 2 3 fff 0 52734a00 52734af1 3e100200 3e102000 0 3 1 3e102200 f123c456
K 1 2 6 fff 0 52734a00 52734af6 3e100200 3e102000 3e100480 12 1 3e102200 f123c456 1 3e102210 f123c457 1 3e102220 f123c458 1 3e102230 f123c459 1 3e102240 f123c45a 1 3e102250 f123c45b
K 1 2 6 fff f 82734785 82734785 3e100300 3e102000 3e100500 f 1 3e102200 f123c456 2 3e102218 7f802231 2 3e102228 7f802232 2 3e102258 7f802235 3 3e102000 0
K 1 3 2 0 0 ffffff00 123400ff 3e100200 3e102000 0 0
K 1 3 3 fff 0 52734a00 52734af1 3e100200 3e102000 0 3 1 3e102200 ffffd8f0
K 1 3 4 455 8 82734700 82734782 3e100200 3e102000 0 6 1 3e102200 ffffd8f0 1 3e102220 ffffd8f0
K 1 3 5 0 8 0 123400ff 3e100200 3e102000 3e100480 0
K 1 3 6 fff 0 52734a00 52734af6 3e100200 3e102000 3e100480 12 1 3e102200 ffffd8f0 1 3e102210 ffffd8f0 1 3e102220 ffffd8f0 1 3e102230 ffffd8f0 1 3e102240 ffffd8f0 1 3e102250 ffffd8f0
K 1 3 6 fff f 82734785 82734785 3e100300 3e102000 3e100500 f 1 3e102200 ffffd8f0 2 3e102218 3b23d70a 2 3e102228 3b23d70a 2 3e102258 3b23d70a 3 3e102000 0
K 1 4 5 fff 8 ab12cdef 123400ff 3e100200 3e102000 3e100480 0
K 2 2 5 fff 8 0 82734785 3e100200 0 3e100480 f 2 3e102208 7f802230 2 3e102218 7f802231 2 3e102228 7f802232 2 3e102238 7f802233 2 3e102248 7f802234
K 2 2 6 41 1 0 52734af1 3e100300 0 3e100480 3 2 3e102208 7f802230
K 2 3 4 41 f 82734782 82734782 3e100300 3e102000 3e100500 6 2 3e102208 3b23d70a 3 3e102000 0
K 2 3 5 fff 0 0 52734af5 3e100200 0 3e100480 f 2 3e102208 3b23d70a 2 3e102218 3b23d70a 2 3e102228 3b23d70a 2 3e102238 3b23d70a 2 3e102248 3b23d70a
K 3 1 4 fff 1 0 52734af3 3e100300 0 0 9 1 3e102200 f123c456 2 3e102218 7f802231 2 3e102228 7f802232
"#;
