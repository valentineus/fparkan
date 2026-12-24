use std::panic::{catch_unwind, AssertUnwindSafe};

use super::*;
use crate::world3d::{close_world_sound_144c1, init_world_sound_13f39};

fn check_world_sound_vectors(text: &str) -> (usize, Option<usize>) {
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
        assert_eq!(kind, "W");
        let [mode, result, flags, refs, esi, created, fault, slot_present, singleton_present, compact_calls, hr_at_callback, refs_at_callback, eax, hr, refs_open, sw, tw, final_eax, closed, singleton_final, refs_final, hr_final] =
            std::array::from_fn(|_| word(&mut row));
        assert!(row.next().is_none(), "case {index} trailing words");

        let path = mode & 3;
        let mut com = CapturedSound {
            request: flags,
            mode: 3 | (mode & 4),
            phase: u32::from(path == 3),
            ..CapturedSound::default()
        };
        let data = initial_data(com.mode);
        let mut globals = initial_globals();
        let mut sound = Sound {
            selected_3a584: SOUND_GUID,
            mode_3a590: 0x7142,
            singleton_3a580: if path == 0 { THIS } else { 0 },
            ..Sound::default()
        };
        let mut stack = input_stack(0, 0x320);
        let mut heap = Heap::default();
        let mut slot = 0x23450009;
        if path == 0 {
            let mut object = vec![0; 34];
            object[0] = SOUND_VTABLE;
            object[1] = if mode & 4 == 0 { DS } else { 0 };
            object[0x50 / 4] = refs;
            object[32..34].fill(NO_VOLUME);
            heap.blocks.insert(THIS, object);
        }

        let mut alloc_count = 0;
        let mut compact_count = 0;
        let mut prior = 0xcccccccc;
        let mut open = || {
            init_world_sound_13f39(
                &mut com,
                &mut stack,
                &mut heap,
                &data,
                &mut globals,
                &mut sound,
                &mut slot,
                [flags & 1, flags & 0x300, flags & 0x1000, flags & 0x20000],
                flags & !0x21301,
                WINDOW,
                |heap, com, size, rva| {
                    assert_eq!((size, rva), (0x88, 0xc5a5), "case {index} allocation");
                    assert!(
                        heap.blocks.is_empty(),
                        "case {index} heap before allocation"
                    );
                    alloc_count += 1;
                    com.trace.push(0x30);
                    if path == 2 {
                        return 0;
                    }
                    heap.blocks
                        .insert(THIS, (0..34).map(|i| 0xee000000 + i).collect());
                    THIS
                },
                |_, globals, ds| {
                    assert_eq!((ds, compact_count), (DS, 0), "case {index} Compact call");
                    compact_count += 1;
                    prior = globals.hresult;
                    if mode & 8 != 0 {
                        globals.hresult = 0x44447890;
                    }
                    result
                },
            )
        };
        if fault != 0 {
            assert_eq!(
                (fault, esi, eax),
                (0x13f7e, 0xcccccccc, 0xcccccccc),
                "case {index} fault row"
            );
            let failure =
                catch_unwind(AssertUnwindSafe(open)).expect_err("expected null sound object");
            let message = failure.downcast_ref::<String>().expect("fault message");
            assert!(
                message.contains("World3D.dll RVA 0x13f7e: null sound object"),
                "case {index}: {message}"
            );
            assert!(heap.blocks.is_empty(), "case {index} heap after fault");
            assert_eq!(refs_open, 0xee000014, "case {index} native allocation fill");
        } else {
            assert_eq!(open(), [esi, eax], "case {index} ESI and EAX");
            assert_eq!(
                heap.word(THIS + 0x50, 0),
                refs_open,
                "case {index} open refs"
            );
        }
        assert_eq!(alloc_count, created, "case {index} allocations");
        assert_eq!(slot, THIS * slot_present, "case {index} acquired slot");
        assert_eq!(
            sound.singleton_3a580,
            THIS * singleton_present,
            "case {index} singleton after open"
        );
        assert_eq!(
            (compact_count, prior),
            (compact_calls, hr_at_callback),
            "case {index} Compact count and entering HRESULT"
        );
        let compact_refs = if compact_count == 0 {
            0
        } else {
            heap.word(THIS + 0x50, 0)
        };
        assert_eq!(
            compact_refs, refs_at_callback,
            "case {index} refs at Compact"
        );
        assert_eq!(
            globals,
            Globals {
                hresult: hr,
                ..initial_globals()
            },
            "case {index} globals after open"
        );
        assert_eq!(
            (u32::from(stack.status), u32::from(stack.tags)),
            (sw, tw),
            "case {index} x87 after open"
        );
        assert!(com.deleted.is_none(), "case {index} free before close");

        if fault != 0 {
            // The native fixture runs FNINIT after its fault before invoking close.
            stack = X87Stack::EMPTY;
        }
        let result = close_world_sound_144c1(
            &mut com,
            &mut stack,
            &mut heap,
            &mut sound,
            &mut slot,
            0x13579ace,
            delete_block,
        );
        assert_eq!(
            (result, slot),
            (final_eax, 0),
            "case {index} close EAX and slot"
        );
        assert_eq!(
            sound.singleton_3a580,
            THIS * singleton_final,
            "case {index} singleton after close"
        );
        assert_eq!(
            u32::from(com.deleted.is_some()),
            closed,
            "case {index} free after close"
        );
        if let Some(object) = com.deleted {
            assert_eq!(object[0x50 / 4], refs_final, "case {index} refs at free");
            assert!(heap.blocks.is_empty(), "case {index} heap after free");
        } else if fault != 0 {
            assert!(
                heap.blocks.is_empty(),
                "case {index} heap after fault and close"
            );
            assert_eq!(
                refs_final, 0xee000014,
                "case {index} native allocation fill after close"
            );
        } else {
            assert_eq!(
                heap.word(THIS + 0x50, 0),
                refs_final,
                "case {index} retained refs"
            );
        }
        assert_eq!(
            globals,
            Globals {
                hresult: hr_final,
                ..initial_globals()
            },
            "case {index} globals after close"
        );
        count += 1;
    }
    (count, reported)
}

#[test]
fn world_sound_matches_original() {
    assert_eq!(check_world_sound_vectors(WORLD_SOUND_VECTORS), (31, None));
}

#[test]
#[ignore = "requires the native s7m20-world.log table"]
fn world_sound_matches_original_full() {
    let path = std::env::var_os("FPARKAN_S7M20_WORLD").expect("set FPARKAN_S7M20_WORLD");
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(check_world_sound_vectors(&text), (1512, Some(1512)));
}

// Rows from s7m20-world.log, captured from GOG World3D.dll and Ngi32.dll.
const WORLD_SOUND_VECTORS: &str = r#"W 0 0 0 1 0 0 0 1 1 1 32143210 2 0 0 2 320 ffff 1 0 1 1 0
W 0 0 10000 1 10000 0 0 1 1 1 32143210 2 0 0 2 320 ffff 1 0 1 1 0
W 0 0 10000 4 10000 0 0 1 1 1 32143210 5 0 0 5 320 ffff 4 0 1 4 0
W 0 0 10000 7ffffffe 10000 0 0 1 1 1 32143210 7fffffff 0 0 7fffffff 320 ffff 7ffffffe 0 1 7ffffffe 0
W 0 1 0 2 0 0 0 1 1 1 32143210 3 1 1 3 320 ffff 2 0 1 2 1
W 0 1 21000 4 21000 0 0 1 1 1 32143210 5 1 1 5 320 ffff 4 0 1 4 1
W 0 80004005 ffffffff 1 ffffffff 0 0 1 1 1 32143210 2 80004005 80004005 2 320 ffff 1 0 1 1 80004005
W 0 80004005 ffffffff 2 ffffffff 0 0 1 1 1 32143210 3 80004005 80004005 3 320 ffff 2 0 1 2 80004005
W 0 7fffffff 10000 1 10000 0 0 1 1 1 32143210 2 7fffffff 7fffffff 2 320 ffff 1 0 1 1 7fffffff
W 0 ffffffff ffffffff 7ffffffe ffffffff 0 0 1 1 1 32143210 7fffffff ffffffff ffffffff 7fffffff 320 ffff 7ffffffe 0 1 7ffffffe ffffffff
W 1 0 0 1 0 1 0 1 1 1 0 1 0 0 1 120 ffff 0 1 0 0 0
W 1 0 10000 1 10000 1 0 1 1 1 0 1 0 0 1 120 ffff 0 1 0 0 0
W 1 80004005 ffffffff 1 ffffffff 1 0 1 1 1 0 1 80004005 80004005 1 120 ffff 0 1 0 0 80004005
W 2 0 10000 1 cccccccc 1 13f7e 0 0 0 cccccccc 0 cccccccc 0 ee000014 320 ffff 13579ace 0 0 ee000014 0
W 3 0 10000 1 10000 1 0 1 1 0 cccccccc 0 0 80000001 1 120 ffff 0 1 0 0 80000001
W 4 0 10000 1 10000 0 0 1 1 0 cccccccc 0 0 32143210 2 320 ffff 1 0 1 1 32143210
W 5 0 10000 1 10000 1 0 1 1 0 cccccccc 0 0 32143210 1 120 ffff 0 1 0 0 32143210
W 6 0 10000 1 cccccccc 1 13f7e 0 0 0 cccccccc 0 cccccccc 32143210 ee000014 320 ffff 13579ace 0 0 ee000014 32143210
W 7 0 10000 1 10000 1 0 1 1 0 cccccccc 0 0 32143210 1 120 ffff 0 1 0 0 32143210
W 8 0 10000 1 10000 0 0 1 1 1 32143210 2 0 0 2 320 ffff 1 0 1 1 0
W 8 80004005 ffffffff 1 ffffffff 0 0 1 1 1 32143210 2 80004005 80004005 2 320 ffff 1 0 1 1 80004005
W 8 80004005 ffffffff 2 ffffffff 0 0 1 1 1 32143210 3 80004005 80004005 3 320 ffff 2 0 1 2 80004005
W 9 0 10000 1 10000 1 0 1 1 1 0 1 0 0 1 120 ffff 0 1 0 0 0
W 9 80004005 ffffffff 1 ffffffff 1 0 1 1 1 0 1 80004005 80004005 1 120 ffff 0 1 0 0 80004005
W a 0 10000 1 cccccccc 1 13f7e 0 0 0 cccccccc 0 cccccccc 0 ee000014 320 ffff 13579ace 0 0 ee000014 0
W b 0 10000 1 10000 1 0 1 1 0 cccccccc 0 0 80000001 1 120 ffff 0 1 0 0 80000001
W c 0 10000 1 10000 0 0 1 1 0 cccccccc 0 0 32143210 2 320 ffff 1 0 1 1 32143210
W d 0 10000 1 10000 1 0 1 1 0 cccccccc 0 0 32143210 1 120 ffff 0 1 0 0 32143210
W e 0 10000 1 cccccccc 1 13f7e 0 0 0 cccccccc 0 cccccccc 32143210 ee000014 320 ffff 13579ace 0 0 ee000014 32143210
W f 0 10000 1 10000 1 0 1 1 0 cccccccc 0 0 32143210 1 120 ffff 0 1 0 0 32143210
W f ffffffff ffffffff 1 ffffffff 1 0 1 1 0 cccccccc 0 0 32143210 1 120 ffff 0 1 0 0 32143210
"#;
