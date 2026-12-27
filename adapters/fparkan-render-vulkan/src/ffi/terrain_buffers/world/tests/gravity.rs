//! Check the Control gravity boundary against the shared Terrain World.

use super::*;
use fparkan_x87::{
    control::timeline::{
        tracking_target::{
            InterfaceReply, PositionDescriptor, TrackingTargetError, TrackingTargetHost,
            TrackingTargetState,
        },
        turret_update::{
            tail::{
                update_tail_27470, TimelineAuxiliary, TimelineTailArithmetic, TimelineTailBinding,
                TimelineTailError, TimelineTailHost, TimelineTailState,
            },
            TimelinePoseState,
        },
        TimelineBinding, TimelineClock, TimelineTrack,
    },
    X87Stack,
};

mod lookup;

struct GravityBoundary<'a> {
    ngi: &'a mut Ngi,
    world: u32,
    calls: Vec<&'static str>,
    gravity: Option<u32>,
}

impl TrackingTargetHost for GravityBoundary<'_> {
    type Object = ();
    type Position = ();
    type Parts = ();
    type Motion = ();
    type Error = &'static str;

    fn owner_identity(&mut self, _: &mut X87Stack) -> Result<u32, Self::Error> {
        unreachable!()
    }
    fn lookup(&mut self, id: u32, _: &mut X87Stack) -> Result<Option<()>, Self::Error> {
        assert_eq!(id, 0);
        self.calls.push("lookup");
        Err("after gravity")
    }
    fn query_position(
        &mut self,
        _: (),
        _: &mut X87Stack,
    ) -> Result<InterfaceReply<()>, Self::Error> {
        unreachable!()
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
        _: (),
        _: u32,
        _: &mut X87Stack,
    ) -> Result<[u32; 3], Self::Error> {
        unreachable!()
    }
    fn query_parts(&mut self, _: (), _: &mut X87Stack) -> Result<InterfaceReply<()>, Self::Error> {
        unreachable!()
    }
    fn part_kind(&mut self, _: (), _: &mut X87Stack) -> Result<u32, Self::Error> {
        unreachable!()
    }
    fn part_sample(&mut self, _: (), _: u32, _: u32, _: &mut X87Stack) -> Result<u32, Self::Error> {
        unreachable!()
    }
    fn query_motion(&mut self, _: (), _: &mut X87Stack) -> Result<InterfaceReply<()>, Self::Error> {
        unreachable!()
    }
    fn velocity(&mut self, _: (), _: u32, _: &mut X87Stack) -> Result<[u32; 3], Self::Error> {
        unreachable!()
    }
    fn cpt_origin(&mut self, _: u32, _: u32, _: &mut X87Stack) -> Result<[u32; 3], Self::Error> {
        unreachable!()
    }
}

impl TimelineTailHost for GravityBoundary<'_> {
    type Auxiliary = ();

    fn gravity(&mut self, _: &mut TimelineTailArithmetic<'_>) -> Result<u32, Self::Error> {
        self.calls.push("gravity");
        let value = control_world_scalar(self.ngi, self.world, 0x27df2, 0x27df5)
            .copied()
            .ok_or("world released")?;
        self.gravity = Some(value);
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
    fn auxiliary_at(&self, _: u32) -> Option<()> {
        unreachable!()
    }
    fn auxiliary(&mut self, _: ()) -> Option<&mut TimelineAuxiliary> {
        unreachable!()
    }
    fn secondary_weight(&self, _: u32) -> Result<Option<u32>, Self::Error> {
        unreachable!()
    }
    fn selector_9(&mut self, _: (), _: &mut TimelineTailArithmetic<'_>) -> Result<(), Self::Error> {
        unreachable!()
    }
}

fn reach_gravity(host: &mut GravityBoundary<'_>) -> Result<(), TimelineTailError<&'static str>> {
    let clock = TimelineClock {
        start_ms: 0,
        end_ms: 0,
        inverse_ms: 0x3f80_0000,
    };
    let mut pose = TimelinePoseState {
        clock,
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
        cached_target: [0, 0xffff_fffe],
    };
    let target = TrackingTargetState {
        target_id: 0,
        part: 0xffff_fffe,
        position: [0; 3],
        speed: 0,
        validity: 2,
    };
    let bindings = [TimelineBinding {
        node: 0,
        binding_flags: 0,
        authored_flags: 0,
        initial: 0,
        rate: 0x3f80_0000,
    }; 2];
    let metadata = [TimelineTailBinding {
        cpt_a: 0,
        cpt_b: 0,
        span: 0x3f80_0000,
    }; 2];
    let mut rows = [TimelineTrack {
        binding: 0,
        current: 0,
        previous: 0,
        target: 0,
        wrap: 0,
    }; 2];
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut scratch = 0;
    let mut errno = 0;
    update_tail_27470(
        &mut pose,
        &mut tail,
        &target,
        &mut rows,
        &bindings,
        &metadata,
        host,
        &mut TimelineTailArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            scratch: &mut scratch,
            errno: &mut errno,
        },
    )
}

#[test]
fn gravity_reads_the_shared_world_output_and_observes_writes_until_release() {
    const INPUT: u32 = 0x4f00_0000;
    const ALTERNATE: u32 = INPUT + 0x10;
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    ngi.acquire_terrain_world_14198(&mut dx7);
    // Control +0x7830 retains the result of GetWorld at its own +0x44.
    let world = ngi.terrain_get_world_166a0(&mut dx7);
    assert_ne!(world, 0);
    assert_eq!(ngi.world_7951a4, world);
    let scalar = &ngi.heap.blocks[&world][3] as *const u32;
    assert!(std::ptr::eq(
        control_world_scalar(&mut ngi, world, 0x15887, 0x1588a).unwrap(),
        scalar,
    ));
    // A live Control reference does not depend on the World3D-local slot.
    let world3d = std::mem::take(&mut ngi.world_7951a4);
    assert!(std::ptr::eq(
        control_world_scalar(&mut ngi, world, 0x27df2, 0x27df5).unwrap(),
        scalar,
    ));
    ngi.world_7951a4 = world3d;

    // A different EAX proves the caller follows the local output pointer.
    ngi.heap.blocks.insert(ALTERNATE, vec![0x1234_5678]);
    let alternate = &ngi.heap.blocks[&ALTERNATE][0] as *const u32;
    let value = control_world_scalar_with(&mut ngi, world, 0x27df2, 0x27df5, |heap, world, out| {
        heap.set_word(out, ALTERNATE, 0x17acb);
        world + 0xc
    })
    .unwrap();
    assert!(std::ptr::eq(value, alternate));
    assert_eq!(*value, 0x1234_5678);
    ngi.heap.blocks.remove(&ALTERNATE).unwrap();

    for expected in [0x4120_0000, 0x8000_0000, 0x7fc0_1234] {
        if expected != 0x4120_0000 {
            ngi.heap.blocks.insert(INPUT, vec![expected]);
            assert_eq!(set_world_scalar_17ad0(&mut ngi.heap, world, INPUT), INPUT);
            ngi.heap.blocks.remove(&INPUT).unwrap();
        }
        assert!(std::ptr::eq(
            control_world_scalar(&mut ngi, world, 0x27df2, 0x27df5).unwrap(),
            scalar,
        ));
        let mut host = GravityBoundary {
            ngi: &mut ngi,
            world,
            calls: Vec::new(),
            gravity: None,
        };
        assert_eq!(
            reach_gravity(&mut host),
            Err(TimelineTailError::Target(TrackingTargetError::Host(
                "after gravity"
            )))
        );
        assert_eq!(host.calls, ["gravity", "lookup"]);
        assert_eq!(host.gravity, Some(expected));
    }

    ngi.close_terrain_world_144fa(&mut dx7);
    assert!(!ngi.heap.mapped(world));
    assert!(control_world_scalar(&mut ngi, world, 0x27df2, 0x27df5).is_none());
    let mut host = GravityBoundary {
        ngi: &mut ngi,
        world,
        calls: Vec::new(),
        gravity: None,
    };
    assert_eq!(
        reach_gravity(&mut host),
        Err(TimelineTailError::Host("world released"))
    );
    assert_eq!(host.calls, ["gravity"]);
    assert_eq!(host.gravity, None);
    ngi.acquire_terrain_world_14198(&mut dx7);
    let next = ngi.world_7951a4;
    assert_ne!(next, world);
    assert!(control_world_scalar(&mut ngi, world, 0x27df2, 0x27df5).is_none());
    assert_eq!(
        *control_world_scalar(&mut ngi, next, 0x27df2, 0x27df5).unwrap(),
        0x4120_0000
    );
    ngi.close_terrain_world_144fa(&mut dx7);
    ngi.close_world_queue_136b1(&mut dx7);
}
