//! Control +0x28c40 follows the same owner's queue after the gravity call.

use super::*;
use fparkan_world::registry::{get_ig_object, get_queue_5230, registration::register_object_55f0};
use fparkan_x87::control::timeline::tracking_target::locate_28c40;

mod damage;
mod position;

const OWNER: u32 = 0x5ffd_1000;
const OBJECT: u32 = 0x5ffd_2000;
const TARGET_ID: u32 = 0x1300_0000;
const DESTINATION: [u32; 3] = [0x3f00_0000, 0x8000_0000, 0x7fc0_1234];
const BEFORE_POSITION: &str = "before IID 0x20";

#[derive(Debug, PartialEq, Eq)]
enum Call {
    Gravity(u32),
    Lookup(u32, Option<u32>),
    Position(u32),
}

fn lookup_registered_from_owner(ngi: &Ngi, id: u32) -> Option<u32> {
    let queue = ngi.heap.word(OWNER + 0x40, 0x28c5e);
    lookup_registered_from_queue(ngi, queue, id, 4)
}

fn lookup_registered_from_queue(ngi: &Ngi, queue: u32, id: u32, id_offset: u32) -> Option<u32> {
    assert_ne!(queue, 0);
    assert_eq!(
        queue,
        get_queue_5230(ngi.queue_count_7951d0, ngi.queue_7951f0)
    );
    assert_eq!(queue, ngi.world_queue_79516c);
    assert_eq!(ngi.heap.word(queue, 0x28c5e), 0x10020a18);
    let mut diagnostic = [0xa5; 128];
    let object = get_ig_object(&ngi.groups_1554a8, id, &mut diagnostic);
    assert_eq!(diagnostic, [0xa5; 128]);
    if object != 0 {
        assert_eq!(ngi.heap.word(object + id_offset, 0x7860), id);
    }
    (object != 0).then_some(object)
}

struct LookupBoundary<'a> {
    ngi: &'a mut Ngi,
    calls: Vec<Call>,
}

impl TrackingTargetHost for LookupBoundary<'_> {
    type Object = u32;
    type Position = ();
    type Parts = ();
    type Motion = ();
    type Error = &'static str;

    fn owner_identity(&mut self, _: &mut X87Stack) -> Result<u32, Self::Error> {
        unreachable!()
    }

    fn lookup(&mut self, id: u32, _: &mut X87Stack) -> Result<Option<u32>, Self::Error> {
        let result = lookup_registered_from_owner(self.ngi, id);
        self.calls.push(Call::Lookup(id, result));
        Ok(result)
    }

    fn query_position(
        &mut self,
        object: u32,
        _: &mut X87Stack,
    ) -> Result<InterfaceReply<()>, Self::Error> {
        assert_eq!(object, OBJECT);
        self.calls.push(Call::Position(object));
        Err(BEFORE_POSITION)
    }

    fn read_position(
        &mut self,
        _: (),
        _: [u32; 2],
        _: PositionDescriptor,
        _: &mut X87Stack,
    ) -> Result<[u32; 3], Self::Error> {
        unreachable!()
    }

    fn world_translation(
        &mut self,
        _: u32,
        _: u32,
        _: &mut X87Stack,
    ) -> Result<[u32; 3], Self::Error> {
        unreachable!()
    }

    fn query_parts(&mut self, _: u32, _: &mut X87Stack) -> Result<InterfaceReply<()>, Self::Error> {
        unreachable!()
    }

    fn part_kind(&mut self, _: (), _: &mut X87Stack) -> Result<u32, Self::Error> {
        unreachable!()
    }

    fn part_sample(&mut self, _: (), _: u32, _: u32, _: &mut X87Stack) -> Result<u32, Self::Error> {
        unreachable!()
    }

    fn query_motion(
        &mut self,
        _: u32,
        _: &mut X87Stack,
    ) -> Result<InterfaceReply<()>, Self::Error> {
        unreachable!()
    }

    fn velocity(&mut self, _: (), _: u32, _: &mut X87Stack) -> Result<[u32; 3], Self::Error> {
        unreachable!()
    }

    fn cpt_origin(&mut self, _: u32, _: u32, _: &mut X87Stack) -> Result<[u32; 3], Self::Error> {
        unreachable!()
    }
}

impl TimelineTailHost for LookupBoundary<'_> {
    type Auxiliary = ();

    fn gravity(&mut self, _: &mut TimelineTailArithmetic<'_>) -> Result<u32, Self::Error> {
        let world = self.ngi.heap.word(OWNER + 0x44, 0x27df2);
        let value = control_world_scalar(self.ngi, world, 0x27df2, 0x27df5)
            .copied()
            .ok_or("world released")?;
        self.calls.push(Call::Gravity(value));
        Ok(value)
    }

    fn tail_cpt(
        &mut self,
        _: u32,
        _: u32,
        _: &mut TimelineTailArithmetic<'_>,
    ) -> Result<([u32; 3], [u32; 3]), Self::Error> {
        unreachable!()
    }

    fn auxiliary_count(&self) -> u32 {
        1
    }

    fn auxiliary_at(&self, index: u32) -> Option<()> {
        assert_eq!(index, 0);
        None
    }

    fn auxiliary(&mut self, _: ()) -> Option<&mut TimelineAuxiliary> {
        unreachable!()
    }

    fn secondary_weight(&self, index: u32) -> Result<Option<u32>, Self::Error> {
        assert_eq!(index, 0);
        Ok(None)
    }

    fn selector_9(&mut self, _: (), _: &mut TimelineTailArithmetic<'_>) -> Result<(), Self::Error> {
        unreachable!()
    }
}

fn attach_owner_and_register_target(ngi: &mut Ngi, world: u32) {
    attach_owner_and_register_target_with(ngi, world, 4, 3);
}

fn attach_owner_and_register_target_with(
    ngi: &mut Ngi,
    world: u32,
    id_offset: u32,
    target_words: usize,
) {
    assert!(!ngi.heap.mapped(OWNER) && !ngi.heap.mapped(OBJECT));
    let mut owner = vec![0; 0x48 / 4];
    owner[0x40 / 4] = get_queue_5230(ngi.queue_count_7951d0, ngi.queue_7951f0);
    owner[0x44 / 4] = world;
    ngi.heap.blocks.insert(OWNER, owner);
    ngi.heap.blocks.insert(OBJECT, vec![0; target_words]);

    let queue = ngi.heap.word(OWNER + 0x40, 0x28c5e);
    let mut count = ngi.heap.word(queue + 4, 0x55f0);
    let result = register_object_55f0(
        &mut ngi.groups_1554a8,
        &mut ngi.classes_3a758,
        &mut count,
        60000,
        0,
        &[],
        OBJECT,
        0,
        None,
        None,
        0,
        &mut ngi.heap,
        |heap, object| heap.word(object + id_offset, 0x560c),
        |_, object| {
            assert_eq!(object, OBJECT);
            3
        },
        |heap, object, id| {
            heap.set_word(object + id_offset, id, 0x599f);
            object
        },
        |_, object, iid, _| {
            assert_eq!((object, iid), (OBJECT, 0x18));
            0
        },
        |_, _, _, _| unreachable!(),
        |_, _| unreachable!(),
        |_, _, _, _| unreachable!(),
        |_, _, _| unreachable!(),
        |_, _, _, _, _, _| unreachable!(),
    );
    assert_eq!(result, 1);
    assert_eq!(ngi.heap.word(OBJECT + id_offset, 0x599f), TARGET_ID);
    ngi.heap.set_word(queue + 4, count, 0x5a19);
}

fn target(id: u32) -> TrackingTargetState {
    TrackingTargetState {
        target_id: id,
        part: 7,
        position: DESTINATION,
        speed: 0,
        validity: 2,
    }
}

fn check_locations(ngi: &mut Ngi) {
    let mut host = LookupBoundary {
        ngi,
        calls: Vec::new(),
    };
    let mut stack = X87Stack::EMPTY;
    let mut destination = DESTINATION;
    assert_eq!(
        locate_28c40(&target(0), &mut destination, &mut host, &mut stack),
        Ok(None)
    );
    assert_eq!(destination, DESTINATION);
    assert_eq!(host.calls, [Call::Lookup(0, None)]);

    host.calls.clear();
    assert_eq!(
        locate_28c40(&target(TARGET_ID), &mut destination, &mut host, &mut stack),
        Err(TrackingTargetError::Host(BEFORE_POSITION))
    );
    assert_eq!(destination, DESTINATION);
    assert_eq!(
        host.calls,
        [
            Call::Lookup(TARGET_ID, Some(OBJECT)),
            Call::Position(OBJECT)
        ]
    );
}

fn check_tail(ngi: &mut Ngi, world: u32) {
    let gravity = *control_world_scalar(ngi, world, 0x27df2, 0x27df5).unwrap();
    let mut host = LookupBoundary {
        ngi,
        calls: Vec::new(),
    };
    let mut pose = TimelinePoseState {
        clock: TimelineClock {
            start_ms: 0,
            end_ms: 0,
            inverse_ms: 0x3f80_0000,
        },
        flags: 0,
        mode: 0x400,
        raw: [0; 3],
        cache: [0; 3],
        cache_elapsed_ms: 0,
        validity: 2,
        readiness: 0,
    };
    let mut tail = TimelineTailState {
        effective_mode: 0x400,
        mode_0_axis_scale: 0,
        cached_target: [0, 7],
    };
    let bindings = [TimelineBinding {
        node: 0,
        binding_flags: 0,
        authored_flags: 0,
        initial: 0,
        rate: 0x3f80_0000,
    }; 3];
    let metadata = [TimelineTailBinding {
        cpt_a: 0,
        cpt_b: 0,
        span: 0x3f80_0000,
    }; 3];
    let mut rows = [TimelineTrack {
        binding: 0,
        current: 0,
        previous: 0,
        target: 0,
        wrap: 0,
    }; 3];
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut scratch = 0;
    let mut errno = 0;
    let result = update_tail_27470(
        &mut pose,
        &mut tail,
        &target(0),
        &mut rows,
        &bindings,
        &metadata,
        &mut host,
        &mut TimelineTailArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            scratch: &mut scratch,
            errno: &mut errno,
        },
    );
    // A missing primary is the next unresolved boundary. No target provider is invoked.
    assert_eq!(
        result,
        Err(TimelineTailError::MissingAuxiliary { index: 0 })
    );
    assert_eq!(host.calls, [Call::Gravity(gravity), Call::Lookup(0, None)]);
}

#[test]
fn control_lookup_uses_the_gravity_owners_live_queue() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    ngi.acquire_terrain_world_14198(&mut dx7);
    let world = ngi.terrain_get_world_166a0(&mut dx7);
    attach_owner_and_register_target(&mut ngi, world);
    check_locations(&mut ngi);
    check_tail(&mut ngi, world);
    ngi.close_terrain_world_144fa(&mut dx7);
    ngi.close_world_queue_136b1(&mut dx7);
}

#[test]
#[ignore = "requires the GOG Control.dll, AniMesh.dll and x86 tracking oracle"]
fn control_lookup_boundary_matches_native() {
    use std::{
        io::Write,
        path::PathBuf,
        process::{Command, Stdio},
    };

    let exe = std::env::var_os("FPARKAN_CONTROL_TRACKING_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_tracking_target.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut child = Command::new(exe)
        .arg(root.join("Control.dll"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("build tools/oracle/control_tracking_target.cpp for x86");
    let mut input = child.stdin.take().unwrap();
    for id in [0, TARGET_ID] {
        let mut packet = [0_u32; 36];
        packet[1] = id;
        packet[2] = 7;
        packet[5..8].copy_from_slice(&DESTINATION);
        for word in packet {
            input.write_all(&word.to_le_bytes()).unwrap();
        }
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout.len(), 2 * 140 * 4);
    let replies: Vec<Vec<u32>> = output
        .stdout
        .chunks_exact(140 * 4)
        .map(|reply| {
            reply
                .chunks_exact(4)
                .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
                .collect()
        })
        .collect();

    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    ngi.acquire_terrain_world_14198(&mut dx7);
    let world = ngi.terrain_get_world_166a0(&mut dx7);
    attach_owner_and_register_target(&mut ngi, world);
    let mut host = LookupBoundary {
        ngi: &mut ngi,
        calls: Vec::new(),
    };
    for (id, reply) in [0, TARGET_ID].into_iter().zip(replies) {
        let mut destination = DESTINATION;
        let mut stack = X87Stack::EMPTY;
        let result = locate_28c40(&target(id), &mut destination, &mut host, &mut stack);
        assert_eq!(destination, DESTINATION);
        assert_eq!(stack, X87Stack::EMPTY);
        assert_eq!(
            &reply[32..41],
            &[2, id, u32::from(id != 0), 0, 0, 0, 0, 0, 0]
        );
        if id == 0 {
            assert_eq!(result, Ok(None));
            assert_eq!(host.calls, [Call::Lookup(0, None)]);
            assert_eq!(reply[0], 0);
            assert_eq!(&reply[3..6], &DESTINATION);
            assert_eq!(reply[31], 1);
            assert_eq!(reply[8], 0x007f_0000);
            assert_eq!(reply[9], 0xffff);
            assert_eq!(&reply[10..30], &[0; 20]);
        } else {
            assert_eq!(result, Err(TrackingTargetError::Host(BEFORE_POSITION)));
            assert_eq!(
                host.calls,
                [
                    Call::Lookup(TARGET_ID, Some(OBJECT)),
                    Call::Position(OBJECT)
                ]
            );
            // The native object reaches its IID 0x20 query immediately after lookup.
            assert_eq!(&reply[41..50], &[3, TARGET_ID, 0x20, 0, 0, 0, 0, 0, 0]);
        }
        host.calls.clear();
    }
    ngi.close_terrain_world_144fa(&mut dx7);
    ngi.close_world_queue_136b1(&mut dx7);
}
