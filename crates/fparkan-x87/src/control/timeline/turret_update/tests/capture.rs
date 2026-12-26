// Four consecutive AutoDemo samples from turret-target-20261226-084023-397,
// slot 6 of one owner. The provider inputs and x87 entry images were not recorded.
use super::*;
use crate::control::timeline::turret_geometry::TimelinePoseGeometry;

struct Axis {
    initial: u32,
    rate: u32,
    span: u32,
    flags: u32,
    authored_flags: u32,
    before: [u32; 4],
    after: [u32; 4],
    angle: [[u32; 3]; 4],
}
struct Sample {
    clock: [u32; 3],
    owner_end: u32,
    end: u32,
    readiness: u32,
    validity: u32,
    axes: [Axis; 2],
}
#[rustfmt::skip]
const SAMPLES: [Sample; 4] = [
    Sample {
        clock: [0x4de88d30u32, 0x4de88d30u32, 0x3f800000u32], owner_end: 0x4de88d32u32,
        end: 0x4de88d32u32, readiness: 0x3f3422c8u32, validity: 0x00000001u32,
        axes: [
            Axis {
                initial: 0x3f000000u32, rate: 0x3f266666u32, span: 0x40c8f5c3u32, flags: 0x00000003u32, authored_flags: 0x00000003u32,
                before: [0x3f000000u32, 0x3f000000u32, 0x3f000000u32, 0x00000001u32],
                after: [0x3f000000u32, 0x3f000000u32, 0x3f0aa64cu32, 0x00000001u32],
                angle: [[0xbc61d262u32, 0xbbf1318au32, 0x3f7ff5d1u32],
                    [0xbc6c15f8u32, 0xbc467777u32, 0x3f85bd3fu32],
                    [0xbc6146b2u32, 0x3efc524au32, 0x3f863759u32],
                    [0xc3a31280u32, 0x437394a4u32, 0x3f69c5dcu32]],
            },
            Axis {
                initial: 0x3de38e39u32, rate: 0x3f19999au32, span: 0x3fc90f4fu32, flags: 0x00000000u32, authored_flags: 0x00000000u32,
                before: [0x3de38e39u32, 0x3de38e39u32, 0x3de38e39u32, 0x00000000u32],
                after: [0x3de38e39u32, 0x3de38e39u32, 0x3de38e39u32, 0x00000000u32],
                angle: [[0x43738dcdu32, 0x43a30a66u32, 0x40b84165u32],
                    [0xbc6c15f8u32, 0xbc467777u32, 0x3f85bd3fu32],
                    [0xc3a30df7u32, 0x4373997cu32, 0xbfd4198eu32],
                    [0xc3a31280u32, 0x437394a4u32, 0x3f69c5dcu32]],
            },
        ],
    },
    Sample {
        clock: [0x4de88d32u32, 0x4de88d32u32, 0x3c800000u32], owner_end: 0x4de88d38u32,
        end: 0x4de88d38u32, readiness: 0x3f5facccu32, validity: 0x00000001u32,
        axes: [
            Axis {
                initial: 0x3f000000u32, rate: 0x3f266666u32, span: 0x40c8f5c3u32, flags: 0x00000003u32, authored_flags: 0x00000003u32,
                before: [0x3f0aa64cu32, 0x3f000000u32, 0x3f0aa64cu32, 0x00000001u32],
                after: [0x3f0aa64cu32, 0x3f0aa64cu32, 0x3f1acfe6u32, 0x00000001u32],
                angle: [[0x00000000u32, 0xb816c000u32, 0x3f7ffda5u32],
                    [0xaa2a7d11u32, 0xbb921254u32, 0x3f85c271u32],
                    [0xaa2a7d11u32, 0x3f001fb5u32, 0x3f85c309u32],
                    [0xc378e209u32, 0x43a11d01u32, 0x3f7bab7cu32]],
            },
            Axis {
                initial: 0x3de38e39u32, rate: 0x3f19999au32, span: 0x3fc90f4fu32, flags: 0x00000000u32, authored_flags: 0x00000000u32,
                before: [0x3de38e39u32, 0x3de38e39u32, 0x3de38e39u32, 0x00000000u32],
                after: [0x3de38e39u32, 0x3de38e39u32, 0x3de38e39u32, 0x00000000u32],
                angle: [[0x43a11c17u32, 0x4378dfbfu32, 0x3c128f1bu32],
                    [0xaa2a7d11u32, 0xbb921254u32, 0x3f85c271u32],
                    [0xc378e209u32, 0x43a11d01u32, 0x3f873df5u32],
                    [0xc378e209u32, 0x43a11d01u32, 0x3f7bab7cu32]],
            },
        ],
    },
    Sample {
        clock: [0x4de88d38u32, 0x4de88d38u32, 0x3baaaaabu32], owner_end: 0x4de88d40u32,
        end: 0x4de88d40u32, readiness: 0x3f7c5b24u32, validity: 0x00000001u32,
        axes: [
            Axis {
                initial: 0x3f000000u32, rate: 0x3f266666u32, span: 0x40c8f5c3u32, flags: 0x00000003u32, authored_flags: 0x00000003u32,
                before: [0x3f1acfe6u32, 0x3f0aa64cu32, 0x3f1acfe6u32, 0x00000001u32],
                after: [0x3f1acfe6u32, 0x3f1acfe6u32, 0x3f18fd78u32, 0x00000001u32],
                angle: [[0x00000000u32, 0xb888e000u32, 0x3f7ffbb9u32],
                    [0x00000000u32, 0xbb929f6fu32, 0x3f85c1e0u32],
                    [0x00000000u32, 0x3f001da3u32, 0x3f85c2f5u32],
                    [0xc36a3418u32, 0x43a67c60u32, 0x3f7e5008u32]],
            },
            Axis {
                initial: 0x3de38e39u32, rate: 0x3f19999au32, span: 0x3fc90f4fu32, flags: 0x00000000u32, authored_flags: 0x00000000u32,
                before: [0x3de38e39u32, 0x3de38e39u32, 0x3de38e39u32, 0x00000000u32],
                after: [0x3de38e39u32, 0x3de38e39u32, 0x3de38e39u32, 0x00000000u32],
                angle: [[0x43a67a2bu32, 0x436a302eu32, 0x3c7a7135u32],
                    [0x00000000u32, 0xbb929f6fu32, 0x3f85c1e0u32],
                    [0xc36a3418u32, 0x43a67c60u32, 0x3f888a0cu32],
                    [0xc36a3418u32, 0x43a67c60u32, 0x3f7e5008u32]],
            },
        ],
    },
    Sample {
        clock: [0x4de88d40u32, 0x4de88d40u32, 0x3b800000u32], owner_end: 0x4de88d43u32,
        end: 0x4de88d43u32, readiness: 0x3f77117au32, validity: 0x00000001u32,
        axes: [
            Axis {
                initial: 0x3f000000u32, rate: 0x3f266666u32, span: 0x40c8f5c3u32, flags: 0x00000003u32, authored_flags: 0x00000003u32,
                before: [0x3f18fd78u32, 0x3f1acfe6u32, 0x3f18fd78u32, 0x00000001u32],
                after: [0x3f18fd78u32, 0x3f18fd78u32, 0x3f148635u32, 0x00000001u32],
                angle: [[0x3c7a0667u32, 0x3a9b38ccu32, 0x3f7ff609u32],
                    [0x3c828879u32, 0xbb509afau32, 0x3f85bea1u32],
                    [0x3c8f00e7u32, 0x3f00731bu32, 0x3f85aa45u32],
                    [0xc34348e2u32, 0x43b29542u32, 0x3f41e8c0u32]],
            },
            Axis {
                initial: 0x3de38e39u32, rate: 0x3f19999au32, span: 0x3fc90f4fu32, flags: 0x00000000u32, authored_flags: 0x00000000u32,
                before: [0x3de38e39u32, 0x3de38e39u32, 0x3de38e39u32, 0x00000000u32],
                after: [0x3de38e39u32, 0x3de38e39u32, 0x3de38e39u32, 0x00000000u32],
                angle: [[0x43b28ec1u32, 0x4343443du32, 0xc0b5d14eu32],
                    [0x3c828879u32, 0xbb509afau32, 0x3f85bea1u32],
                    [0xc3433dc5u32, 0x43b295b0u32, 0x406686c0u32],
                    [0xc34348e2u32, 0x43b29542u32, 0x3f41e8c0u32]],
            },
        ],
    },
];

#[test]
fn four_native_pose_samples_match_tracks_clock_and_readiness() {
    for (n, sample) in SAMPLES.iter().enumerate() {
        let bindings = std::array::from_fn::<_, 2, _>(|i| TimelineBinding {
            node: i as u32,
            binding_flags: sample.axes[i].flags,
            authored_flags: sample.axes[i].authored_flags,
            initial: sample.axes[i].initial,
            rate: sample.axes[i].rate,
        });
        let mut rows = std::array::from_fn::<_, 2, _>(|i| {
            let [current, previous, target, wrap] = sample.axes[i].before;
            TimelineTrack {
                binding: i as u32,
                current,
                previous,
                target,
                wrap: wrap as u8,
            }
        });
        let [start_ms, end_ms, inverse_ms] = sample.clock;
        let mut state = TimelinePoseState {
            clock: TimelineClock {
                start_ms,
                end_ms,
                inverse_ms,
            },
            mode: 0x400,
            flags: 0x0015_0000,
            raw: [0; 3],
            cache: [0; 3],
            cache_elapsed_ms: 0,
            validity: 1,
            readiness: 0,
        };
        let input = TimelinePoseInput {
            owner_start_ms: start_ms,
            owner_end_ms: sample.owner_end,
            hold_end: false,
            complement: false,
            mode_400_accepted: true,
            spans: sample.axes.each_ref().map(|axis| axis.span),
            delta_ms: 0,
        };
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0x3f40_0000);
        let incoming = stack;
        let (mut mxcsr, mut errno) = (0x1f80, 0);
        let mut calls = Vec::new();
        let [normal, origin, reference, point] = sample.axes[0].angle;
        let geometry = TimelinePoseGeometry {
            normal,
            origin,
            reference,
            point,
        };
        let [pitch_normal, pitch_origin, pitch_reference, pitch_point] = sample.axes[1].angle;
        assert_eq!((origin, point), (pitch_origin, pitch_point));
        update_phases_27470(
            &mut state,
            input,
            &bindings,
            &mut rows,
            &mut stack,
            &mut mxcsr,
            &mut errno,
            |i, stack, mxcsr, errno| {
                calls.push(i);
                if i == 0 {
                    geometry.yaw(stack, mxcsr, errno);
                } else {
                    let mut probe = *stack;
                    assert_eq!(
                        geometry.pitch_plane(&mut probe),
                        (pitch_normal, pitch_reference),
                        "sample {}, pitch angle arguments",
                        n + 1,
                    );
                    assert_eq!(probe.tags, stack.tags);
                    assert_eq!(probe.status & 0x3800, stack.status & 0x3800);
                    geometry.pitch(stack, mxcsr, errno);
                }
                Ok::<_, ()>(())
            },
        )
        .unwrap();
        assert_eq!(calls, [0, 1]);
        for (i, row) in rows.iter().enumerate() {
            assert_eq!(
                [row.current, row.previous, row.target, u32::from(row.wrap)],
                sample.axes[i].after,
                "sample {}, axis {i}",
                n + 1
            );
        }
        assert_eq!(
            state.clock,
            TimelineClock {
                start_ms,
                end_ms: sample.end,
                inverse_ms
            }
        );
        assert_eq!(state.readiness, sample.readiness, "sample {}", n + 1);
        assert_eq!(state.validity, sample.validity, "sample {}", n + 1);
        assert_eq!(stack.tags, incoming.tags);
        assert_eq!(stack.status & 0x3800, incoming.status & 0x3800);
        assert_eq!(stack.st[0], incoming.st[0]);
    }
}
