//! Controlled World3D removal through the loaded building's real interfaces.

use super::*;
use fparkan_msh::animesh_scene::{query::query_secondary_12d0, SceneStateWord};
use fparkan_terrain::{
    building_identity::identity_33540,
    building_query::{query_33ab0, BUILDING_TABLE, SCENE_TABLE},
    landscape::query_scene_10680,
};
use fparkan_world::registry::{
    class_objects_7a00, first_landscape_79d0, registration::unregister_object_5ea0, LIMIT_WORD,
};
use fparkan_x87::behavior::{
    identity::{identity_8720, OWNER_TABLE},
    log::{set_logic_id_8580, LogError, LogHost, LogText},
};

const BUILDING: u32 = 0x1000;
const QUEUE: u32 = 0x2000;
const SYSTEM: u32 = 0x3000;
const AGENT: u32 = 0x4000;
const BEHAVIOR: u32 = 0x6000;
const QUERY_OUT: u32 = 0x8000;
const LAND: u32 = 0x100004;
const LOGGER: u32 = IMAGE + 0x67010;
const NEXT_LOG: u32 = 0x600000;
const LOG_TABLE: u32 = 0x610000;
const FILE: u32 = 0x620000;
const FILE_HANDLE: u32 = 0x12345678;
const LOG_ID: u32 = 0x76543210;
const AGENT_ID: u32 = 0x13000000;
const AUX: usize = (0x15e148 - 0x1554a8) / 4;
const STAMP: usize = (0x158388 - 0x1554a8) / 4;

// The stream and CRT are controlled test boundaries. Their enabled result is
// derived from the live fields, and formatting remains enabled in this fixture.
#[derive(Debug, PartialEq, Eq)]
enum RecordedText {
    Address(u32),
    Bytes(Vec<u8>),
}

#[derive(Default)]
struct TestLog {
    calls: Vec<(u32, u32, u32)>,
    text: Vec<RecordedText>,
}

impl LogHost for TestLog {
    fn call(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        receiver: u32,
        method: u32,
        args: &[u32],
        site: u32,
    ) -> Result<u32, LogError> {
        let slot = method.wrapping_sub(0x70000000);
        self.calls.push((receiver, slot, site));
        Ok(match slot {
            0 => {
                assert!(args.is_empty());
                FILE
            }
            4 => {
                assert_eq!(args, [FILE]);
                0
            }
            0x14 => {
                assert!(args.is_empty());
                0
            }
            0x18 => {
                assert!(args.is_empty());
                let enabled = heap.word(receiver + 0x120, site) != 0;
                let current = heap.word(receiver + 0x128, site) as i32;
                let limit = heap.word(receiver + 0x124, site) as i32;
                u32::from(enabled && current <= limit)
            }
            _ => panic!("unexpected log method {method:#x} at {site:#x}"),
        })
    }

    fn format_file(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        file: u32,
        format: u32,
        text: LogText<'_>,
        _: u32,
    ) -> Result<i32, LogError> {
        assert_eq!((file, format), (FILE_HANDLE, IMAGE + 0x63b80));
        assert_eq!(heap.word(BEHAVIOR + 0xaf8, 0), LOG_ID);
        self.text.push(match text {
            LogText::Address(address) => RecordedText::Address(address),
            LogText::Bytes(bytes) => RecordedText::Bytes(bytes.to_vec()),
        });
        Ok(0)
    }
}

#[derive(Default)]
struct Dispatch {
    calls: Vec<(u32, u32, u32)>,
    log: TestLog,
}

impl SystemUpdateHost for Dispatch {
    type Error = LogError;

    fn timestamp(&mut self, _: &mut Heap, _: u32) -> u64 {
        panic!("profiling is absent from this fixture")
    }

    fn log_stream(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, LogError> {
        panic!("the removed building is non-null")
    }

    fn log_text(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, LogError> {
        panic!("the removed building is non-null")
    }

    fn query(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        object: u32,
        method: u32,
        iid: u32,
        out: u32,
        site: u32,
    ) -> Result<u32, LogError> {
        assert_eq!(
            (object, method, iid, out),
            (BUILDING, IMAGE + 0x33ab0, 0x10, QUERY_OUT)
        );
        self.calls.push((site, object, method));
        let mut result = heap.word(out, site);
        let eax = query_33ab0(
            heap,
            object,
            iid,
            &mut result,
            |heap, receiver, method, iid, out| {
                assert_eq!((receiver, method), (AGENT + 0x130, IMAGE + 0x12d0));
                query_secondary_12d0(iid, out, |offset| {
                    Ok::<_, ()>(heap.word(receiver + offset, 0x12e5))
                })
                .unwrap()
            },
        );
        heap.set_word(out, result, site);
        Ok(eax)
    }

    fn identity(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        object: u32,
        method: u32,
        site: u32,
    ) -> Result<u32, LogError> {
        assert_eq!((object, method), (BEHAVIOR, IMAGE + 0x8720));
        let id = identity_8720(heap, object);
        self.calls.push((site, object, id));
        Ok(id)
    }

    fn update(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        object: u32,
        method: u32,
        value: u32,
        site: u32,
    ) -> Result<u32, LogError> {
        assert_eq!(
            (object, method, value),
            (BEHAVIOR, IMAGE + 0x8580, u32::MAX)
        );
        self.calls.push((site, object, value));
        set_logic_id_8580(heap, stack, object, value, IMAGE, &mut self.log)
    }
}

struct Fixture {
    heap: Heap,
    stack: X87Stack,
    dispatch: Dispatch,
    classes: Vec<u32>,
}

impl Fixture {
    fn new(present: bool) -> Self {
        let mut heap = Heap::default();
        for (address, size) in [
            (BUILDING, 0x130 / 4),
            (BUILDING_TABLE, 0x30 / 4),
            (SCENE_TABLE, 1),
            (AGENT, 0x7bc / 4),
            (0x100201d4, 0x2c / 4),
            (BEHAVIOR, 0xb00 / 4),
            (OWNER_TABLE, 0x34 / 4),
            (LOGGER, 0x140 / 4),
            (NEXT_LOG, 0x140 / 4),
            (LOG_TABLE, 7),
            (FILE, 0x140 / 4),
            (QUERY_OUT, 1),
            (SYSTEM, 1),
            (IMAGE + 0x39810, 5),
        ] {
            heap.blocks.insert(address, vec![0; size]);
        }
        heap.blocks.insert(0x100201cc, vec![IMAGE + 0x12d0]);
        heap.blocks.insert(QUEUE, vec![0x10020a18]);
        heap.blocks.insert(IMAGE + 0x42fcc, vec![0]);
        let mut land = vec![0; 0x7bf0 / 4];
        land[0] = 0x100644d0;
        land[0x7bec / 4] = SYSTEM;
        heap.blocks.insert(LAND - 4, land);
        for (address, value) in [
            (BUILDING, BUILDING_TABLE),
            (BUILDING + 8, SCENE_TABLE),
            (BUILDING_TABLE, IMAGE + 0x33ab0),
            (SCENE_TABLE, IMAGE + 0x339f0),
            (BUILDING + 0x30, AGENT),
            (BUILDING + 0x34, AGENT + 0x130),
            (AGENT, 0x100201d4),
            (0x100201d4 + 0x24, IMAGE + 0x17d60),
            (AGENT + 0x120, AGENT_ID),
            (AGENT + 0x130, 0x100201cc),
            (AGENT + 0x17c, BEHAVIOR),
            (AGENT + 0x1d8, if present { BEHAVIOR } else { 0 }),
            (BEHAVIOR, OWNER_TABLE),
            (BEHAVIOR + 0xaf8, LOG_ID),
            (OWNER_TABLE + 0x2c, IMAGE + 0x8580),
            (OWNER_TABLE + 0x30, IMAGE + 0x8720),
            (SYSTEM, IMAGE + 0x39810),
            (IMAGE + 0x39810 + 0x10, IMAGE + 0x1fa20),
            (QUERY_OUT, 0x5555aaaa),
            (LOGGER, LOG_TABLE),
            (LOGGER + 4, NEXT_LOG),
            (LOGGER + 0x120, 1),
            (LOGGER + 0x124, 2),
            (NEXT_LOG, LOG_TABLE),
            (FILE + 4, FILE_HANDLE),
        ] {
            heap.set_word(address, value, 0);
        }
        for slot in [0, 4, 0x14, 0x18] {
            heap.set_word(LOG_TABLE + slot, 0x70000000 + slot, 0);
        }
        let mut classes = vec![0; 5 * 3001];
        classes[3001] = 1;
        classes[3002] = LAND;
        classes[3 * 3001] = 1;
        classes[3 * 3001 + 1] = BUILDING;
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0x3fc00000);
        Self {
            heap,
            stack,
            dispatch: Dispatch::default(),
            classes,
        }
    }
}

#[test]
fn unregister_loaded_building_reaches_behavior_and_logs_the_rejection() {
    for present in [false, true] {
        let mut fixture = Fixture::new(present);
        let initial_stack = fixture.stack;
        let mut groups = vec![0; LIMIT_WORD + 2];
        groups[0] = BUILDING;
        groups[AUX] = 0xaaaa;
        groups[LIMIT_WORD] = 1;
        let mut classes = fixture.classes.clone();
        let mut count = 1;
        let result = unregister_object_5ea0(
            &mut groups,
            &mut classes,
            &mut count,
            42,
            QUEUE,
            BUILDING,
            &mut fixture,
            |ctx, scene| {
                let mut result = None;
                let id = identity_33540(
                    &mut ctx.heap,
                    &mut ctx.stack,
                    scene,
                    0,
                    |heap, _, agent, _, method, _| {
                        assert_eq!((agent, method), (AGENT, IMAGE + 0x17d60));
                        let id = SceneStateWord::from_scene_17d60(&heap.blocks[&agent]).unwrap();
                        result = Some(id);
                        id
                    },
                );
                assert_eq!(Some(id), result);
                id
            },
            |ctx, queue| {
                first_landscape_79d0(
                    queue,
                    |_, kind, count| class_objects_7a00(&ctx.classes, kind, count),
                    |address| ctx.classes[((address - 0x1003a758) / 4) as usize],
                )
            },
            |ctx, scene, id, out| {
                query_scene_10680(&ctx.heap, scene, id, out, |_, _, _| {
                    panic!("unexpected outer landscape")
                })
            },
            |ctx, groups, system, scene| {
                assert_eq!((groups[0], groups[AUX], groups[STAMP]), (0, 0, 42));
                notify_removed_system_5fc2(
                    &mut ctx.heap,
                    &mut ctx.stack,
                    system,
                    scene,
                    QUERY_OUT,
                    &mut ctx.dispatch,
                )
                .unwrap()
            },
            |_, _, _, _| panic!("unexpected diagnostic"),
            |_, _, _| panic!("unexpected error"),
        );
        assert_eq!(
            (
                result,
                count,
                groups[0],
                groups[AUX],
                groups[STAMP],
                groups[LIMIT_WORD]
            ),
            (1, 0, 0, 0, 42, 0)
        );
        assert_eq!(classes[3 * 3001], 0);
        assert_eq!(
            fixture.heap.word(QUERY_OUT, 0),
            if present { BEHAVIOR } else { 0 }
        );
        assert_eq!(fixture.heap.word(BEHAVIOR + 0xaf8, 0), LOG_ID);
        assert_eq!(fixture.stack, initial_stack);
        let calls = &fixture.dispatch.calls;
        assert_eq!(calls[0], (0x1fabb, BUILDING, IMAGE + 0x33ab0));
        if present {
            assert_eq!(
                &calls[1..],
                &[(0x1fac8, BEHAVIOR, LOG_ID), (0x1fad4, BEHAVIOR, u32::MAX)]
            );
            assert_eq!(
                fixture.dispatch.log.text,
                [
                    RecordedText::Address(IMAGE + 0x63118),
                    RecordedText::Address(IMAGE + 0x5dcdc),
                    RecordedText::Bytes(b"0xFFFFFFFF\0".to_vec()),
                    RecordedText::Address(IMAGE + 0x5dce8),
                ]
            );
            assert_eq!(
                fixture.dispatch.log.calls,
                [
                    (LOGGER, 0, 0x45617),
                    (LOGGER, 4, 0x45649),
                    (NEXT_LOG, 0x18, 0x45105),
                    (NEXT_LOG, 0x14, 0x45181),
                    (NEXT_LOG, 0, 0x45188),
                    (NEXT_LOG, 4, 0x4519d),
                    (NEXT_LOG, 0x18, 0x4532b),
                    (NEXT_LOG, 0x14, 0x453b7),
                    (NEXT_LOG, 0, 0x453d8),
                    (NEXT_LOG, 4, 0x453ed),
                    (NEXT_LOG, 0x18, 0x45105),
                    (NEXT_LOG, 0x14, 0x45181),
                    (NEXT_LOG, 0, 0x45188),
                    (NEXT_LOG, 4, 0x4519d),
                ]
            );
        } else {
            assert_eq!(calls.len(), 1);
            assert!(fixture.dispatch.log.text.is_empty());
        }
    }
}
