use super::*;
use crate::control::{
    camera::points::{evaluate_point_1b4f0, CameraPoint, PointArithmetic, PointOutputs},
    timeline::{
        tracking_target::{InterfaceReply, PositionDescriptor},
        turret_update::{update_27470, TimelineUpdateHost, TimelineUpdateInput},
        TimelineClock,
    },
};

mod oracle;

const IDENTITY: [u32; 16] = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE];
const OWN: u32 = 0x1300_0006;
const TARGET: u32 = 0x1300_0000;
const PART: u32 = 7;
const ORIGIN: [u32; 3] = [0x3e80_0000, 0xbe00_0000, ONE];
const YAW_REFERENCE: [u32; 3] = [0x3e80_0000, 0x3f00_0000, ONE];
const WORLD: [u32; 3] = [0x4040_0000, 0xc080_0000, 0x4000_0000];
const INITIAL: TimelineAuxiliary = TimelineAuxiliary {
    speed: 0,
    gravity_factor: 0,
    target: [0, 0xffff_fffe],
    cpt_b: u32::MAX,
    cpt_a: u32::MAX,
    phase_result: 0xa5,
    state: 2,
    selector_sample: 0,
    indicator: 0x55aa_4213,
};

struct Fixture {
    input: [u32; 24],
    auxiliaries: [TimelineAuxiliary; 3],
    selector_reads: [usize; 3],
    lookup_count: u32,
    events: Vec<u32>,
    mxcsr: u32,
}

impl Fixture {
    fn cpt(
        &mut self,
        index: u32,
        mode: u32,
        direction: bool,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    ) -> ([u32; 3], [u32; 3]) {
        let (position, facing) = match index {
            0 => (ORIGIN, [0, 0, ONE]),
            1 => (YAW_REFERENCE, [ONE, 0, 0]),
            _ => panic!("fixture CPT {index}"),
        };
        let mut memory = [0_u8; 88];
        for (dst, word) in memory[..64].chunks_exact_mut(4).zip(IDENTITY) {
            dst.copy_from_slice(&word.to_le_bytes());
        }
        evaluate_point_1b4f0(
            CameraPoint {
                node: index,
                position,
                direction: facing,
            },
            [ONE; 3],
            mode,
            PointOutputs {
                position: Some(64),
                direction: direction.then_some(76),
            },
            &mut memory,
            PointArithmetic { stack, mxcsr },
            |node, mode, _, _, _| {
                self.events.push(0x5300_0000 | (mode << 8) | node);
                Some(0)
            },
        )
        .unwrap();
        let words = |at| {
            std::array::from_fn(|i| {
                let offset = at + i * 4;
                u32::from_le_bytes(memory[offset..offset + 4].try_into().unwrap())
            })
        };
        (words(64), words(76))
    }
}

impl TrackingTargetHost for Fixture {
    type Object = u32;
    type Position = ();
    type Parts = ();
    type Motion = ();
    type Error = ();

    fn owner_identity(&mut self, _: &mut X87Stack) -> Result<u32, ()> {
        Ok(OWN)
    }

    fn lookup(&mut self, id: u32, _: &mut X87Stack) -> Result<Option<u32>, ()> {
        if self.input[6] & 0x100 != 0 {
            return Err(());
        }
        self.lookup_count += 1;
        let hit = id == TARGET && !(self.lookup_count == 2 && self.input[4] != 0);
        self.events
            .push((if hit { 0x5100_0000 } else { 0x5000_0000 }) | self.lookup_count);
        Ok(hit.then_some(TARGET))
    }

    fn query_position(&mut self, object: u32, _: &mut X87Stack) -> Result<InterfaceReply<()>, ()> {
        assert_eq!(object, TARGET);
        self.events.push(0x20);
        Ok(InterfaceReply {
            reported: false,
            pointer: None,
        })
    }

    fn read_position(
        &mut self,
        _: (),
        _: [u32; 2],
        _: PositionDescriptor,
        _: &mut X87Stack,
    ) -> Result<[u32; 3], ()> {
        unreachable!("fixture uses the transform provider")
    }

    fn world_translation(
        &mut self,
        object: u32,
        selector: u32,
        _: &mut X87Stack,
    ) -> Result<[u32; 3], ()> {
        assert_eq!((object, selector), (TARGET, 2));
        self.events.push(0x2000_0002);
        Ok(WORLD)
    }

    fn query_parts(&mut self, object: u32, _: &mut X87Stack) -> Result<InterfaceReply<()>, ()> {
        assert_eq!(object, TARGET);
        self.events.push(0x16);
        let reported = self.input[3] != 0;
        Ok(InterfaceReply {
            reported,
            pointer: reported.then_some(()),
        })
    }

    fn part_kind(&mut self, _: (), _: &mut X87Stack) -> Result<u32, ()> {
        self.events.push(0x2c);
        Ok(3)
    }

    fn part_sample(
        &mut self,
        _: (),
        part: u32,
        selector: u32,
        _: &mut X87Stack,
    ) -> Result<u32, ()> {
        assert_eq!((part, selector), (PART, 1));
        self.events.push(0x1600_0007);
        Ok(0xbf80_0000)
    }

    fn query_motion(&mut self, object: u32, _: &mut X87Stack) -> Result<InterfaceReply<()>, ()> {
        assert_eq!(object, TARGET);
        self.events.push(0x0a);
        Ok(InterfaceReply {
            reported: true,
            pointer: Some(()),
        })
    }

    fn velocity(&mut self, _: (), selector: u32, _: &mut X87Stack) -> Result<[u32; 3], ()> {
        assert_eq!(selector, 0x27);
        self.events.push(0x0a00_0027);
        Ok([0x4000_0000, 0x4080_0000, 0x3f00_0000])
    }

    fn cpt_origin(&mut self, index: u32, mode: u32, stack: &mut X87Stack) -> Result<[u32; 3], ()> {
        let mut mxcsr = self.mxcsr;
        let (position, _) = self.cpt(index, mode, false, stack, &mut mxcsr);
        self.mxcsr = mxcsr;
        Ok(position)
    }
}

impl TimelineTailHost for Fixture {
    type Auxiliary = usize;

    fn gravity(&mut self, _: &mut TimelineTailArithmetic<'_>) -> Result<u32, ()> {
        self.events.push(0x5200_0010);
        Ok(self.input[7])
    }

    fn tail_cpt(
        &mut self,
        index: u32,
        mode: u32,
        arithmetic: &mut TimelineTailArithmetic<'_>,
    ) -> Result<([u32; 3], [u32; 3]), ()> {
        Ok(self.cpt(index, mode, true, arithmetic.stack, arithmetic.mxcsr))
    }

    fn auxiliary_count(&self) -> u32 {
        self.input[1]
    }

    fn auxiliary_at(&self, index: u32) -> Option<usize> {
        (index < self.auxiliary_count()).then_some(index as usize)
    }

    fn auxiliary(&mut self, auxiliary: usize) -> Option<&mut TimelineAuxiliary> {
        self.auxiliaries.get_mut(auxiliary)
    }

    fn secondary_weight(&self, index: u32) -> Result<Option<u32>, ()> {
        Ok((index == 0 && self.input[8] != 0).then_some(self.input[9]))
    }

    fn selector_9(
        &mut self,
        auxiliary: usize,
        arithmetic: &mut TimelineTailArithmetic<'_>,
    ) -> Result<(), ()> {
        self.events.push(0x5400_0000 + auxiliary as u32);
        let call = self.selector_reads[auxiliary];
        assert!(call < 2);
        let state = self.auxiliaries[auxiliary];
        assert_eq!((state.state, state.selector_sample), (2, 0));
        if call == 0 {
            assert_eq!(
                (state.target, state.cpt_a, state.cpt_b, state.indicator),
                (
                    INITIAL.target,
                    INITIAL.cpt_a,
                    INITIAL.cpt_b,
                    INITIAL.indicator
                )
            );
        } else {
            let first = self.input[16 + auxiliary];
            let magnitude = first & 0x7fff_ffff;
            let clear = self.input[0] == 0x200
                && (magnitude > 0x7f80_0000 || first >> 31 != 0 && magnitude != 0);
            let pair = if clear {
                INITIAL.target
            } else {
                [TARGET, PART]
            };
            assert_eq!(
                (state.target, state.cpt_a, state.cpt_b, state.indicator),
                (pair, 0, 1, 0)
            );
        }
        arithmetic
            .stack
            .fld_m32(self.input[16 + 3 * call + auxiliary]);
        self.selector_reads[auxiliary] += 1;
        Ok(())
    }
}

impl TimelineUpdateHost for Fixture {
    fn pose_cpt(
        &mut self,
        index: u32,
        direction: bool,
        arithmetic: &mut TimelineTailArithmetic<'_>,
    ) -> Result<([u32; 3], [u32; 3]), ()> {
        Ok(self.cpt(index, 0, direction, arithmetic.stack, arithmetic.mxcsr))
    }

    fn pose_source(&mut self) -> Result<([u32; 4], [u32; 16]), ()> {
        let quaternion = if self.input[6] & 0x20 != 0 {
            [0x3f35_04f3, 0, 0, 0x3f35_04f3]
        } else {
            [ONE, 0, 0, 0]
        };
        let mut body = IDENTITY;
        if self.input[6] & 0x40 != 0 {
            body[3] = 0x3ec0_0000;
            body[7] = 0xbe80_0000;
            body[11] = 0x3f00_0000;
        }
        Ok((quaternion, body))
    }
}

fn words(p: [u32; 24]) -> [u32; 119] {
    let mut host = Fixture {
        input: p,
        auxiliaries: [INITIAL; 3],
        selector_reads: [0; 3],
        lookup_count: 0,
        events: Vec::new(),
        mxcsr: 0x1f80,
    };
    for (i, aux) in host.auxiliaries.iter_mut().take(p[1] as usize).enumerate() {
        aux.speed = p[10 + i];
        aux.gravity_factor = p[13 + i];
    }
    let initial = [
        0x3f00_0000,
        0x3e00_0000,
        0x3d80_0000,
        0x3d80_0000,
        0x3d80_0000,
    ];
    let bindings: [TimelineBinding; 5] = std::array::from_fn(|i| {
        let binding_flags = match i {
            0 => 3,
            1 => ((p[6] >> 3) & 1) * 2,
            2 => ((p[6] & 1) * 0x40) | (((p[6] >> 2) & 1) * 0x2000),
            3 => ((p[6] >> 1) & 1) * 0x2000,
            _ => 0,
        };
        TimelineBinding {
            node: i as u32,
            binding_flags,
            authored_flags: 0,
            initial: initial[i],
            rate: 0x3f19_999a,
        }
    });
    let metadata: [TimelineTailBinding; 5] = std::array::from_fn(|i| TimelineTailBinding {
        cpt_a: 0,
        cpt_b: 1,
        span: if i == 0 { 0x40c8_f5c3 } else { 0x3fc9_0f4f },
    });
    let mut rows: [TimelineTrack; 5] = std::array::from_fn(|i| TimelineTrack {
        binding: i as u32,
        current: 0x3e00_0000,
        previous: 0x3e80_0000,
        target: 0x3ec0_0000,
        wrap: u8::from(i == 0),
    });
    let mut pose = TimelinePoseState {
        clock: TimelineClock {
            start_ms: 0x447a_0000,
            end_ms: 0x4482_0000,
            inverse_ms: 0x3ccc_cccd,
        },
        flags: 0,
        mode: p[0],
        raw: [0x3e80_0000, 0x3e00_0000, ONE],
        cache: [0; 3],
        cache_elapsed_ms: 0,
        validity: 0,
        readiness: 0,
    };
    let mut target = TrackingTargetState {
        target_id: TARGET,
        part: PART,
        position: pose.raw,
        speed: 0x4120_0000,
        validity: 0,
    };
    let mut stack = X87Stack::EMPTY;
    if p[22] != 0 {
        stack.fld_m32(p[23]);
    }
    let mut mxcsr = host.mxcsr;
    let mut scratch = 0x7654_3210;
    let mut errno = 0x1234_5678;
    let mut tail = TimelineTailState {
        effective_mode: 0,
        mode_0_axis_scale: 0,
        cached_target: if p[5] != 0 { [TARGET, PART] } else { [0; 2] },
    };
    update_27470(
        &mut pose,
        &mut tail,
        &mut target,
        &mut rows[..p[2] as usize],
        &bindings,
        &metadata,
        TimelineUpdateInput {
            owner_start_ms: 0x447a_0000,
            owner_end_ms: if p[6] & 0x10 != 0 {
                0x4487_0000
            } else {
                0x4482_0000
            },
            hold_end: p[6] & 0x10 == 0,
            complement: p[6] & 0x80 != 0,
            delta_ms: 0x4180_0000,
            owner_velocity: [0; 3],
        },
        &mut host,
        &mut TimelineTailArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            scratch: &mut scratch,
            errno: &mut errno,
        },
    )
    .unwrap();

    let mut out = [0; 119];
    out[..3].copy_from_slice(&[
        pose.clock.start_ms,
        pose.clock.end_ms,
        pose.clock.inverse_ms,
    ]);
    out[3..6].copy_from_slice(&pose.raw);
    out[6..9].copy_from_slice(&pose.cache);
    out[9..17].copy_from_slice(&[
        pose.cache_elapsed_ms,
        pose.validity,
        pose.readiness,
        pose.flags,
        target.target_id,
        target.part,
        tail.cached_target[0],
        tail.cached_target[1],
    ]);
    for (dst, row) in out[17..37].chunks_exact_mut(4).zip(rows) {
        dst.copy_from_slice(&[row.current, row.previous, row.target, u32::from(row.wrap)]);
    }
    for (dst, aux) in out[37..61]
        .chunks_exact_mut(8)
        .zip(host.auxiliaries)
        .take(p[1] as usize)
    {
        dst.copy_from_slice(&[
            aux.target[0],
            aux.target[1],
            aux.cpt_b,
            aux.cpt_a,
            0x1234_5600 | u32::from(aux.phase_result),
            aux.state,
            aux.selector_sample,
            aux.indicator,
        ]);
    }
    out[61] = 0x007f_0000 | u32::from(stack.status);
    out[62] = u32::from(stack.tags);
    for (dst, b) in out[63..83]
        .iter_mut()
        .zip(stack.st.as_flattened().chunks_exact(4))
    {
        *dst = u32::from_le_bytes(b.try_into().unwrap());
    }
    out[83..87].copy_from_slice(&[mxcsr, scratch, errno, host.events.len() as u32]);
    out[87..87 + host.events.len()].copy_from_slice(&host.events);
    out
}

// Captured while reducing seed 160880, case 33. Mode 0x777 leaves the
// restored x87 payload intact, even under an IA32 build of the fixture.
const IDLE: [u32; 24] = [
    0x777, 0, 2, 0, 1, 1, 6, 0x85e14ecd, 1, 0xc141514f, 0xbf6ffe73, 0, 0xc204e34e, 0x42096cdc, 0,
    0xc0cae42e, 0x7fc01234, 0x80000000, 0x3fe29f71, 0x40c9613b, 0xc1c3832f, 0x6b77f7ba, 0,
    0xc1e699fa,
];

#[test]
fn idle_tail_preserves_the_payload_of_all_empty_registers() {
    let mut expected = [0; 119];
    expected[..6].copy_from_slice(&[
        0x447a0000, 0x44820000, 0x3ccccccd, 0x3e800000, 0x3e000000, 0x3f800000,
    ]);
    expected[13..17].copy_from_slice(&[0x13000000, 7, 0x13000000, 7]);
    for row in expected[17..37].chunks_exact_mut(4) {
        row[..3].copy_from_slice(&[0x3e000000, 0x3e800000, 0x3ec00000]);
    }
    expected[20] = 1;
    expected[61..63].copy_from_slice(&[0x007f0000, 0xffff]);
    expected[83..86].copy_from_slice(&[0x1f80, 0x76543210, 0x12345678]);
    assert_eq!(words(IDLE), expected);
}

fn baseline() -> [u32; 24] {
    [
        0x400,
        3,
        5,
        0,
        0,
        0,
        0,
        0x411c_cccd,
        1,
        0x3f00_0000,
        0x4220_0000,
        0x4220_0000,
        0x4220_0000,
        0x3ca3_d70a,
        0x3ca3_d70a,
        0x3ca3_d70a,
        0xbf80_0000,
        0x7fc0_4321,
        ONE,
        0xbf80_0000,
        0x7fc0_4321,
        ONE,
        0,
        0,
    ]
}

#[test]
fn repeated_lookup_miss_keeps_the_mode_zero_direction() {
    let p = baseline();
    let hit = words(p);
    let mut p = p;
    p[4] = 1;
    let miss = words(p);
    assert_eq!(&hit[3..6], &[0x4078_005c, 0xc00f_ff48, 0x400e_0017]);
    assert_eq!(&hit[3..6], &miss[3..6]);
    assert_eq!((hit[1], miss[1]), (0x4482_e1b0, 0x4482_724e));
    assert_eq!((hit[31], miss[31]), (0x3e1c_e8c2, 0x3e1a_c547));
    assert_eq!((hit[84], miss[84]), (0x4135_04f3, 0x4100_0000));
}

#[test]
fn selector_nine_uses_the_second_reply_to_publish_the_sample() {
    let mut p = baseline();
    p[0] = 0x200;
    p[19] = 0x3f00_0000;
    let out = words(p);
    assert_eq!(
        &out[37..45],
        &[0, 0xffff_fffe, 1, 0, 0x1234_5600, 2, 0x3f00_0000, 0]
    );
    assert_eq!(
        &out[92..98],
        &[
            0x5400_0000,
            0x5400_0000,
            0x5400_0001,
            0x5400_0001,
            0x5400_0002,
            0x5400_0002
        ]
    );
}

#[test]
fn tracking_error_keeps_the_shared_pose_words() {
    use crate::control::timeline::{
        tracking_target::{TrackingTargetError, TrackingTargetState},
        turret_update::TimelineUpdateError,
        TimelineBinding, TimelineClock, TimelineTrack,
    };

    let mut input = baseline();
    input[6] = 0x100;
    let mut host = Fixture {
        input,
        auxiliaries: [INITIAL; 3],
        selector_reads: [0; 3],
        lookup_count: 0,
        events: Vec::new(),
        mxcsr: 0x1f80,
    };
    let mut pose = TimelinePoseState {
        clock: TimelineClock {
            start_ms: 0,
            end_ms: 0,
            inverse_ms: ONE,
        },
        flags: 0,
        mode: 0x400,
        raw: [ONE, 0, 0],
        cache: [0; 3],
        cache_elapsed_ms: 0,
        validity: 7,
        readiness: 0,
    };
    let mut target = TrackingTargetState {
        target_id: TARGET,
        part: PART,
        position: [0; 3],
        speed: ONE,
        validity: 0,
    };
    let mut tail = TimelineTailState {
        effective_mode: 0,
        mode_0_axis_scale: 0,
        cached_target: [0; 2],
    };
    let binding = TimelineBinding {
        node: 0,
        binding_flags: 0,
        authored_flags: 0,
        initial: 0,
        rate: ONE,
    };
    let mut rows = [TimelineTrack {
        binding: 0,
        current: 0,
        previous: 0,
        target: 0,
        wrap: 0,
    }; 2];
    let metadata = [TimelineTailBinding {
        cpt_a: 0,
        cpt_b: 1,
        span: ONE,
    }];
    let mut stack = X87Stack::EMPTY;
    let (mut mxcsr, mut scratch, mut errno) = (0x1f80, 0, 0);
    let result = update_27470(
        &mut pose,
        &mut tail,
        &mut target,
        &mut rows,
        &[binding],
        &metadata,
        TimelineUpdateInput {
            owner_start_ms: 0,
            owner_end_ms: 0,
            hold_end: true,
            complement: false,
            delta_ms: 0,
            owner_velocity: [0; 3],
        },
        &mut host,
        &mut TimelineTailArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            scratch: &mut scratch,
            errno: &mut errno,
        },
    );
    assert!(matches!(
        result,
        Err(TimelineUpdateError::Tracking(TrackingTargetError::Host(())))
    ));
    assert_eq!((pose.raw, pose.validity), ([ONE, 0, 0], 2));
    assert_eq!(
        (target.position, target.validity),
        (pose.raw, pose.validity)
    );
}
