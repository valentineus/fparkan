use super::{convergence_2a610, WeaponSightAxis, WeaponSightHost};
use crate::{
    control::camera::points::{
        evaluate_point_1b4f0, CameraPoint, PointArithmetic, PointError, PointOutputs,
    },
    X87Stack,
};

#[derive(Clone, Copy, Debug)]
struct Input {
    muzzle: [u32; 3],
    origin: [u32; 3],
    sight: [u32; 3],
    initial_direction: [u32; 3],
    hit: [u32; 3],
    ray_eax: u32,
    mxcsr: u32,
    mode: u32,
}

struct NativeCase {
    name: &'static str,
    input: Input,
    result_hex: &'static str,
}

// Results from the unmodified GOG DLL, including both x87 states.
#[rustfmt::skip]
const NATIVE: &[NativeCase] = &[
    NativeCase {
        name: "miss",
        input: Input {
            muzzle: [0x3f800000, 0x00000000, 0x00000000],
            origin: [0x00000000, 0x00000000, 0x00000000],
            sight: [0x00000000, 0x3f800000, 0x00000000],
            initial_direction: [0xdeadbeef, 0x80000000, 0x7fa12345],
            hit: [0x00000000, 0x41a00000, 0x00000000],
            ray_eax: 0x00000000, mxcsr: 0x00001f80, mode: 0,
        },
        result_hex: "efbeadde000000804523a17f000000000000000000fb9f4000000000000000005f1c744900000000ff0f000000000000000000000000000000000000feffffffffffffffffffffffffffffff01000000020000000000000002000000020000000100000020000000ffff000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f0000000000000000000000000000000000000000801f000020000000ffff000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f0000000000000000000000000000000000000000801f000000f87f3fff0f00000000c842",
    },
    NativeCase {
        name: "near_20",
        input: Input {
            muzzle: [0x3f800000, 0x00000000, 0x00000000],
            origin: [0x00000000, 0x00000000, 0x00000000],
            sight: [0x00000000, 0x3f800000, 0x00000000],
            initial_direction: [0xdeadbeef, 0x80000000, 0x7fa12345],
            hit: [0x00000000, 0x41a00000, 0x00000000],
            ray_eax: 0x00000001, mxcsr: 0x00001f80, mode: 0,
        },
        result_hex: "00d823bc80f97f3f00000000010000000000000000fb9f4000000000000000005f1c744900000000ff0f000000000000000000000000000000000000feffffffffffffffffffffffffffffff01000000020000000000000002000000020000000100000020000000ffff000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f0000000000000000000000000000000000000000801f000020000000ffff000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f000000000000000000000000000000cbf9c70540a01f0000cbf9c742ff0f00000000c842",
    },
    NativeCase {
        name: "equal_100",
        input: Input {
            muzzle: [0x3f800000, 0x00000000, 0x00000000],
            origin: [0x00000000, 0x00000000, 0x00000000],
            sight: [0x00000000, 0x3f800000, 0x00000000],
            initial_direction: [0xdeadbeef, 0x80000000, 0x7fa12345],
            hit: [0x00000000, 0x42c80000, 0x00000000],
            ray_eax: 0x00000001, mxcsr: 0x00001f80, mode: 1,
        },
        result_hex: "00d823bcc000803f00000000010000000000000000fb9f4000000000000000005f1c744900000000ff0f000000000000000000000000000000000000feffffffffffffffffffffffffffffff01000000020000000000000002000000020000000100000020380000ff3f000000000000000000c0ff3f000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f0000000000000000000000000000000000000000801f000020780000ff3f000000000000000000c0ff3f000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f000000000000409c0c4000000000004b06c80540a01f00004b06c842ff0f00000000c842",
    },
    NativeCase {
        name: "below_100_ulp",
        input: Input {
            muzzle: [0x3f800000, 0x00000000, 0x00000000],
            origin: [0x00000000, 0x00000000, 0x00000000],
            sight: [0x00000000, 0x3f800000, 0x00000000],
            initial_direction: [0xdeadbeef, 0x80000000, 0x7fa12345],
            hit: [0x00000000, 0x42c7ffff, 0x00000000],
            ray_eax: 0x00000001, mxcsr: 0x00001f80, mode: 0,
        },
        result_hex: "00d823bc80f97f3f00000000010000000000000000fb9f4000000000000000005f1c744900000000ff0f000000000000000000000000000000000000feffffffffffffffffffffffffffffff01000000020000000000000002000000020000000100000020000000ffff000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f0000000000000000000000000000000000000000801f000020000000ffff000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f000000000000000000000000000000cbf9c70540a01f0000cbf9c742ff0f00000000c842",
    },
    NativeCase {
        name: "above_100_ulp",
        input: Input {
            muzzle: [0x3f800000, 0x00000000, 0x00000000],
            origin: [0x00000000, 0x00000000, 0x00000000],
            sight: [0x00000000, 0x3f800000, 0x00000000],
            initial_direction: [0xdeadbeef, 0x80000000, 0x7fa12345],
            hit: [0x00000000, 0x42c80001, 0x00000000],
            ray_eax: 0x00000001, mxcsr: 0x00001f80, mode: 0,
        },
        result_hex: "00d823bcc100803f00000000010000000000000000fb9f4000000000000000005f1c744900000000ff0f000000000000000000000000000000000000feffffffffffffffffffffffffffffff01000000020000000000000002000000020000000100000020000000ffff000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f0000000000000000000000000000000000000000801f000020010000ffff000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f000000000000409c0c4000000000004d06c80540a01f00004d06c842ff0f00000000c842",
    },
    NativeCase {
        name: "far_200",
        input: Input {
            muzzle: [0x3f800000, 0x00000000, 0x00000000],
            origin: [0x00000000, 0x00000000, 0x00000000],
            sight: [0x00000000, 0x3f800000, 0x00000000],
            initial_direction: [0xdeadbeef, 0x80000000, 0x7fa12345],
            hit: [0x00000000, 0x43480000, 0x00000000],
            ray_eax: 0x00000001, mxcsr: 0x00001f80, mode: 2,
        },
        result_hex: "00d8a3bbc000803f0000000001000000000000000000c0ff00000000000000000000c0ff00000000ff0f000000000000000000000000000000000000feffffffffffffffffffffffffffffff01000000020000000000000002000000020000000100000061300000ffcf0000000000000000009000c0000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f0000000000000000000000000000000000000000801f000061750000ffcf0000000000000000009000c0000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f000000000000409c0c4000000000007402c80640a01f000074024843ff0f00000000c842",
    },
    NativeCase {
        name: "translated_near",
        input: Input {
            muzzle: [0x41400000, 0xc0400000, 0x40c00000],
            origin: [0x41200000, 0x40000000, 0xc0800000],
            sight: [0x40000000, 0x40400000, 0x40800000],
            initial_direction: [0xdeadbeef, 0x80000000, 0x7fa12345],
            hit: [0x41300000, 0x40800000, 0xc0400000],
            ray_eax: 0x00000002, mxcsr: 0x00009f80, mode: 0,
        },
        result_hex: "3415bd3ee755233fb4f02c3f0100000040b63d41c0229940007092be1e5ab548c60208499e583549ff0f000000000000000000000000000000000000feffffffffffffffffffffffffffffff01000000020000000000000002000000020000000100000020000000ffff0000000000000000000000000000000000000080004000000000000000c0004000000000000000c000400000000000000080014000000000000000c00040000000000000b2ed00400000000000007092fdbf809f000020000000ffff0000000000000000000000000000000000000080004000000000000000c0004000000000000000c000400000000000000080014000000000000000c000400000000000408f94044000000000009f45be0540a09f00009f45be42ff0f00000000c842",
    },
    NativeCase {
        name: "translated_far",
        input: Input {
            muzzle: [0xc0800000, 0x40c00000, 0x40e00000],
            origin: [0x41a00000, 0x41f00000, 0x42200000],
            sight: [0xc0400000, 0x40800000, 0x40a00000],
            initial_direction: [0xdeadbeef, 0x80000000, 0x7fa12345],
            hit: [0x43200000, 0xc25c0000, 0x43480000],
            ray_eax: 0x00000100, mxcsr: 0x00001fa0, mode: 1,
        },
        result_hex: "4028213f40c56fbe90a73d3f01000000a0078f414050034250242e426c25cfc87d1c0a49c5a32c49ff0f000000000000000000000000000000000000feffffffffffffffffffffffffffffff01000000020000000000000002000000020000000100000020380000ff3f000000000000000000c0ff3f00000000000000c000c0000000000000008001400000000000000080014000000000000000a001400000000000000080014000000000000045e2004000000000005024ae0440a01f000020390000ff3f000000000000000000c0ff3f00000000000000c000c0000000000000008001400000000000000080014000000000000000a0014000000000000000800140000000000000409c0c400000000000ce40820740a01f0000ce408243ff0f00000000c842",
    },
    NativeCase {
        name: "zero_sight",
        input: Input {
            muzzle: [0x3f800000, 0x40000000, 0x40400000],
            origin: [0x40a00000, 0x40c00000, 0x40e00000],
            sight: [0x00000000, 0x00000000, 0x00000000],
            initial_direction: [0xdeadbeef, 0x80000000, 0x7fa12345],
            hit: [0x40a00000, 0x40c00000, 0x40e00000],
            ray_eax: 0xffffffff, mxcsr: 0x00001f80, mode: 2,
        },
        result_hex: "00c8133f00c8133f00c8133f010000000000a0400000c0ff0000e0400000a0400000c0ff0000e040ff0f000000000000000000000000000000000000feffffffffffffffffffffffffffffff01000000020000000000000002000000020000000100000061300000ffcf0000000000000000009000c000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000e00140801f000061750000ffcf0000000000000000009000c00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000409c0c40000000000000acdd0140801f000000acdd40ff0f00000000c842",
    },
    NativeCase {
        name: "coincident",
        input: Input {
            muzzle: [0x00000000, 0x00000000, 0x00000000],
            origin: [0x00000000, 0x00000000, 0x00000000],
            sight: [0x00000000, 0x3f800000, 0x00000000],
            initial_direction: [0xdeadbeef, 0x80000000, 0x7fa12345],
            hit: [0x00000000, 0x00000000, 0x00000000],
            ray_eax: 0x00000001, mxcsr: 0x00001f80, mode: 0,
        },
        result_hex: "000000000003803f00000000010000000000000000fb9f4000000000000000005f1c744900000000ff0f000000000000000000000000000000000000feffffffffffffffffffffffffffffff01000000020000000000000002000000020000000100000020000000ffff000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f0000000000000000000000000000000000000000801f000020000000ffff000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f0000000000000000000000000000006ffec70540a01f00006ffec742ff0f00000000c842",
    },
    NativeCase {
        name: "negative_hit",
        input: Input {
            muzzle: [0xbf800000, 0x40800000, 0xc1100000],
            origin: [0x3f800000, 0xc0000000, 0x40400000],
            sight: [0xc0000000, 0xc0400000, 0x40c00000],
            initial_direction: [0xdeadbeef, 0x80000000, 0x7fa12345],
            hit: [0xc1200000, 0xc2200000, 0x00000000],
            ray_eax: 0x00000001, mxcsr: 0x00009f80, mode: 1,
        },
        result_hex: "41fd71beb179debeb1795e3f010000000068dbbec09184c08023e94012818bc80b42d1c8fb415149ff0f000000000000000000000000000000000000feffffffffffffffffffffffffffffff01000000020000000000000002000000020000000100000020380000ff3f000000000000000000c0ff3f000000000000008000c000000000000000c000c000000000000000c000c000000000000000c0014000000000000000c000c00000000000802389014000000000008023e90140809f000020380000ff3f000000000000000000c0ff3f000000000000008000c000000000000000c000c000000000000000c000c000000000000000c0014000000000000000c000c000000000008090e403c00000000000fdd8e00540a09f0000fdd8e042ff0f00000000c842",
    },
    NativeCase {
        name: "nan_hit",
        input: Input {
            muzzle: [0x3f800000, 0x00000000, 0x00000000],
            origin: [0x00000000, 0x00000000, 0x00000000],
            sight: [0x00000000, 0x3f800000, 0x00000000],
            initial_direction: [0xdeadbeef, 0x80000000, 0x7fa12345],
            hit: [0x7fc12345, 0x00000000, 0x00000000],
            ray_eax: 0x00000001, mxcsr: 0x00001f80, mode: 0,
        },
        result_hex: "4523c17f0000000000000000010000000000000000fb9f4000000000000000005f1c744900000000ff0f000000000000000000000000000000000000feffffffffffffffffffffffffffffff01000000020000000000000002000000020000000100000020000000ffff000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f0000000000000000000000000000000000000000801f000021450000ffff000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f000000000000409c0c4000000000000062cac13f811f00000062ca20ff0f00000000c842",
    },
    NativeCase {
        name: "snan_sight",
        input: Input {
            muzzle: [0x3f800000, 0x00000000, 0x00000000],
            origin: [0x00000000, 0x00000000, 0x00000000],
            sight: [0x7fa12345, 0x3f800000, 0x00000000],
            initial_direction: [0xdeadbeef, 0x80000000, 0x7fa12345],
            hit: [0x3f800000, 0x40000000, 0x40400000],
            ray_eax: 0x00000001, mxcsr: 0x00001f80, mode: 1,
        },
        result_hex: "4523e17f4523e17f4523e17f010000004523e17f4523e17f4523e17f4523e17f4523e17f4523e17fff0f000000000000000000000000000000000000feffffffffffffffffffffffffffffff01000000020000000000000002000000020000000100000001380000ff3f000000000000000000c0ff3f00000000004523e1ff7f0000000000000080ff3f00000000004523e1ff7f0000000000000000000000000000004523e1ff7f00000000004523e1ff7f00000000004523e1ff7f811f000001380000ff3f000000000000000000c0ff3f00000000004523e1ff7f0000000000000080ff3f00000000004523e1ff7f0000000000000000000000000000004523e1ff7f00000000004523e1ff7f00000000000062cac13f811f00000062ca20ff0f00000000c842",
    },
    NativeCase {
        name: "infinite_origin",
        input: Input {
            muzzle: [0x3f800000, 0x00000000, 0x00000000],
            origin: [0x7f800000, 0x00000000, 0x00000000],
            sight: [0x00000000, 0x3f800000, 0x00000000],
            initial_direction: [0xdeadbeef, 0x80000000, 0x7fa12345],
            hit: [0x00000000, 0x00000000, 0x00000000],
            ray_eax: 0x00000001, mxcsr: 0x00001f80, mode: 2,
        },
        result_hex: "00f87fbf0000000000000000010000000000807f0000c0ff0000c0ff0000807f0000c0ff0000c0ffff0f000000000000000000000000000000000000feffffffffffffffffffffffffffffff01000000020000000000000002000000020000000100000061300000ffcf0000000000000000009000c0000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f0000000000000000000000000000000000c0ffff801f000061750000ffcf0000000000000000009000c0000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f000000000000409c0c40000000000000f8fffe3f801f000000f87f3fff0f00000000c842",
    },
    NativeCase {
        name: "tiny_sight",
        input: Input {
            muzzle: [0x00000000, 0x00000000, 0x00000000],
            origin: [0x00000000, 0x00000000, 0x00000000],
            sight: [0x00000001, 0x80000001, 0x00800000],
            initial_direction: [0xdeadbeef, 0x80000000, 0x7fa12345],
            hit: [0x80000000, 0x00000001, 0x00000000],
            ray_eax: 0x00000001, mxcsr: 0x00009f80, mode: 0,
        },
        result_hex: "a0000034a00000b4a000803f010000000062ca140062ca9400624a20e5679a1de5679a9de5671a29ff0f000000000000000000000000000000000000feffffffffffffffffffffffffffffff01000000020000000000000002000000020000000100000022000000ffff00000000000000000000000000000000000000806a3f00000000000000806abf00000000000000806abf0000000000000080813f00000000000000806abf00000000000062cac03f00000000000062cac03fb29f000022000000ffff00000000000000000000000000000000000000806a3f00000000000000806abf00000000000000806abf0000000000000080813f00000000000000806abf000000000080fafcad3f0000000000bbfbfcc43fb29f0000bbfb7c22ff0f00000000c842",
    },
    NativeCase {
        name: "snan_muzzle",
        input: Input {
            muzzle: [0xffa54321, 0x80000000, 0x00000000],
            origin: [0x00000000, 0x00000000, 0x00000000],
            sight: [0x00000000, 0x3f800000, 0x00000000],
            initial_direction: [0xdeadbeef, 0x80000000, 0x7fa12345],
            hit: [0x00000000, 0x43480000, 0x00000000],
            ray_eax: 0x00000001, mxcsr: 0x00001f80, mode: 0,
        },
        result_hex: "2143e5ff80fafc6100000000010000000000000000fb9f4000000000000000005f1c744900000000ff0f000000000000000000000000000000000000feffffffffffffffffffffffffffffff01000000020000000000000002000000020000000100000020000000ffff000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f0000000000000000000000000000000000000000801f000021010000ffff000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f000000000000409c0c4000000000000062cac13f811f00000062ca20ff0f00000000c842",
    },
];

const FILTER: u32 = 0x0000_0fff;
const MINIMUM: u32 = 0x42c8_0000;
const ONE: u32 = 0x3f80_0000;
const IDENTITY: [u32; 16] = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE];

struct RayRecord {
    start: [u32; 3],
    end: [u32; 3],
    rect: [u32; 4],
    header: [u32; 5],
    stack: X87Stack,
    mxcsr: u32,
}

struct Host {
    input: Input,
    nodes: Vec<[u32; 2]>,
    ray: Option<RayRecord>,
}

impl WeaponSightHost for Host {
    type Error = PointError;

    fn sight_cpt(&mut self, axis: WeaponSightAxis) -> Result<u32, Self::Error> {
        Ok(match axis {
            WeaponSightAxis::Direction => 0,
            WeaponSightAxis::Origin => 1,
        })
    }

    fn ray_filter(&mut self) -> Result<u32, Self::Error> {
        Ok(FILTER)
    }

    fn minimum_range(&mut self) -> Result<u32, Self::Error> {
        Ok(MINIMUM)
    }

    fn point(
        &mut self,
        cpt: u32,
        mode: u32,
        position: Option<&mut [u32; 3]>,
        direction: Option<&mut [u32; 3]>,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    ) -> Result<(), Self::Error> {
        let point = match cpt {
            0 => CameraPoint {
                node: 0,
                position: [0; 3],
                direction: self.input.sight,
            },
            1 => CameraPoint {
                node: 1,
                position: self.input.origin,
                direction: [0; 3],
            },
            _ => panic!("unexpected CPT {cpt}"),
        };
        assert_eq!(position.is_some(), cpt == 1);
        assert_eq!(direction.is_some(), cpt == 0);
        let outputs = PointOutputs {
            position: position.as_ref().map(|_| 0),
            direction: direction.as_ref().map(|_| 12),
        };
        let mut memory = [0; 88];
        evaluate_point_1b4f0(
            point,
            [ONE; 3],
            mode,
            outputs,
            &mut memory,
            PointArithmetic { stack, mxcsr },
            |node, mode, memory, _, _| {
                self.nodes.push([node, mode]);
                for (bytes, word) in memory[24..88].chunks_exact_mut(4).zip(IDENTITY) {
                    bytes.copy_from_slice(&word.to_le_bytes());
                }
                Some(24)
            },
        )?;
        if let Some(position) = position {
            *position = std::array::from_fn(|i| {
                u32::from_le_bytes(memory[4 * i..4 * i + 4].try_into().unwrap())
            });
        }
        if let Some(direction) = direction {
            *direction = std::array::from_fn(|i| {
                u32::from_le_bytes(memory[12 + 4 * i..16 + 4 * i].try_into().unwrap())
            });
        }
        Ok(())
    }

    fn ray(
        &mut self,
        start: &[u32; 3],
        end: &[u32; 3],
        rect: &[u32; 4],
        hit: &mut [u32; 8],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    ) -> Result<i32, Self::Error> {
        assert!(self.ray.is_none());
        self.ray = Some(RayRecord {
            start: *start,
            end: *end,
            rect: *rect,
            header: hit[..5].try_into().unwrap(),
            stack: *stack,
            mxcsr: *mxcsr,
        });
        if self.input.ray_eax != 0 {
            hit[5..].copy_from_slice(&self.input.hit);
        }
        Ok(self.input.ray_eax as i32)
    }
}

fn initial_stack(mode: u32) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    if mode >= 1 {
        stack.fld_m32(0x3fc0_0000);
    }
    if mode >= 2 {
        stack.fld_m32(0xc010_0000);
        stack.status |= 0x0020;
    }
    stack
}

fn packet(input: Input) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(REQUEST + RESULT);
    for word in input
        .muzzle
        .into_iter()
        .chain(input.origin)
        .chain(input.sight)
        .chain(input.initial_direction)
        .chain(input.hit)
        .chain([input.ray_eax, input.mxcsr, input.mode])
    {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.resize(REQUEST + RESULT, 0xa5);
    bytes
}

fn write_words(bytes: &mut Vec<u8>, words: impl IntoIterator<Item = u32>) {
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
}

fn write_state(bytes: &mut Vec<u8>, stack: X87Stack, mxcsr: u32) {
    write_words(bytes, [u32::from(stack.status), u32::from(stack.tags)]);
    bytes.extend_from_slice(&stack.st.concat());
    write_words(bytes, [mxcsr]);
}

const REQUEST: usize = 72;
const RESULT: usize = 296;

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESULT);
    let w: [u32; 18] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    let input = Input {
        muzzle: w[0..3].try_into().unwrap(),
        origin: w[3..6].try_into().unwrap(),
        sight: w[6..9].try_into().unwrap(),
        initial_direction: w[9..12].try_into().unwrap(),
        hit: w[12..15].try_into().unwrap(),
        ray_eax: w[15],
        mxcsr: w[16],
        mode: w[17],
    };
    let mut host = Host {
        input,
        nodes: Vec::new(),
        ray: None,
    };
    let mut stack = initial_stack(input.mode);
    let mut mxcsr = input.mxcsr;
    let mut cell = 0xdead_beef;
    let mut direction = input.initial_direction;
    let hit = convergence_2a610(
        &mut host,
        &mut stack,
        input.muzzle,
        &mut direction,
        &mut mxcsr,
        &mut cell,
    )
    .unwrap();
    let ray = host.ray.unwrap();
    assert_eq!(host.nodes.len(), 2);
    let mut result = Vec::with_capacity(RESULT);
    write_words(&mut result, direction.into_iter().chain([u32::from(hit)]));
    write_words(
        &mut result,
        ray.start
            .into_iter()
            .chain(ray.end)
            .chain(ray.rect)
            .chain(ray.header),
    );
    write_words(&mut result, host.nodes.into_iter().flatten().chain([2, 1]));
    write_state(&mut result, ray.stack, ray.mxcsr);
    write_state(&mut result, stack, mxcsr);
    write_words(&mut result, [cell, FILTER, MINIMUM]);
    assert_eq!(result.len(), RESULT);
    bytes[REQUEST..].copy_from_slice(&result);
    0
}

#[test]
fn saved_native_vectors() {
    for case in NATIVE {
        let mut bytes = packet(case.input);
        run_packet(&mut bytes);
        let expected: Vec<_> = case
            .result_hex
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect();
        compare_output(&bytes[REQUEST..], &expected, case.name);
    }
}

fn compare_output(actual: &[u8], expected: &[u8], name: &str) {
    assert_eq!(actual.len(), expected.len());
    if let Some((at, (actual, expected))) = actual
        .iter()
        .zip(expected)
        .enumerate()
        .find(|(_, (actual, expected))| actual != expected)
    {
        panic!("{name} output byte {at:#x}: native {expected:#04x}, Rust {actual:#04x}");
    }
}

#[test]
fn host_errors_stop_at_the_failing_call() {
    #[derive(Debug, PartialEq, Eq)]
    struct Failed(usize);
    struct FailingHost {
        fail: usize,
        calls: Vec<u32>,
    }
    impl WeaponSightHost for FailingHost {
        type Error = Failed;

        fn sight_cpt(&mut self, axis: WeaponSightAxis) -> Result<u32, Self::Error> {
            Ok(match axis {
                WeaponSightAxis::Direction => 7,
                WeaponSightAxis::Origin => 8,
            })
        }

        fn ray_filter(&mut self) -> Result<u32, Self::Error> {
            Ok(42)
        }

        fn minimum_range(&mut self) -> Result<u32, Self::Error> {
            panic!("miss or failure stops before the minimum read")
        }

        fn point(
            &mut self,
            cpt: u32,
            mode: u32,
            _: Option<&mut [u32; 3]>,
            _: Option<&mut [u32; 3]>,
            _: &mut X87Stack,
            _: &mut u32,
        ) -> Result<(), Self::Error> {
            assert_eq!(mode, 2);
            self.calls.push(cpt);
            if self.calls.len() == self.fail {
                Err(Failed(self.fail))
            } else {
                Ok(())
            }
        }

        fn ray(
            &mut self,
            _: &[u32; 3],
            _: &[u32; 3],
            _: &[u32; 4],
            _: &mut [u32; 8],
            stack: &mut X87Stack,
            mxcsr: &mut u32,
        ) -> Result<i32, Self::Error> {
            self.calls.push(99);
            stack.status |= 1;
            *mxcsr |= 1;
            Err(Failed(self.fail))
        }
    }
    for fail in 1..=3 {
        let mut host = FailingHost {
            fail,
            calls: Vec::new(),
        };
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        let mut cell = 0;
        let mut direction = [1, 2, 3];
        let result = convergence_2a610(
            &mut host,
            &mut stack,
            [0; 3],
            &mut direction,
            &mut mxcsr,
            &mut cell,
        );
        assert_eq!(result, Err(Failed(fail)));
        assert_eq!(host.calls, [8, 7, 99][..fail]);
        assert_eq!(direction, [1, 2, 3]);
        if fail == 3 {
            assert_eq!(stack.status & 1, 1);
            assert_eq!(mxcsr & 1, 1);
        }
    }
}

#[test]
fn rereads_direction_filter_and_minimum_after_their_providers() {
    struct MutableSight {
        phase: u32,
        direction_cpt: u32,
        filter: u32,
        minimum: u32,
    }

    impl WeaponSightHost for MutableSight {
        type Error = std::convert::Infallible;

        fn sight_cpt(&mut self, axis: WeaponSightAxis) -> Result<u32, Self::Error> {
            Ok(match axis {
                WeaponSightAxis::Origin => 10,
                WeaponSightAxis::Direction => self.direction_cpt,
            })
        }

        fn ray_filter(&mut self) -> Result<u32, Self::Error> {
            assert_eq!(self.phase, 2);
            Ok(self.filter)
        }

        fn minimum_range(&mut self) -> Result<u32, Self::Error> {
            assert_eq!(self.phase, 3);
            Ok(self.minimum)
        }

        fn point(
            &mut self,
            cpt: u32,
            mode: u32,
            position: Option<&mut [u32; 3]>,
            direction: Option<&mut [u32; 3]>,
            _: &mut X87Stack,
            _: &mut u32,
        ) -> Result<(), Self::Error> {
            assert_eq!(mode, 2);
            self.phase += 1;
            if let Some(position) = position {
                assert_eq!(cpt, 10);
                assert!(direction.is_none());
                *position = [0; 3];
                self.direction_cpt = 21;
            } else {
                assert_eq!(cpt, 21);
                *direction.unwrap() = [0, ONE, 0];
                self.filter = 0xabc;
            }
            Ok(())
        }

        fn ray(
            &mut self,
            _: &[u32; 3],
            _: &[u32; 3],
            rect: &[u32; 4],
            hit: &mut [u32; 8],
            _: &mut X87Stack,
            _: &mut u32,
        ) -> Result<i32, Self::Error> {
            assert_eq!(rect, &[0xabc, 0, 0, 0]);
            self.minimum = 100.0_f32.to_bits();
            hit[5..].copy_from_slice(&[0, 20.0_f32.to_bits(), 0]);
            self.phase = 3;
            Ok(1)
        }
    }

    let mut host = MutableSight {
        phase: 0,
        direction_cpt: 20,
        filter: 0,
        minimum: 0,
    };
    let mut stack = X87Stack::EMPTY;
    let mut direction = [0; 3];
    assert_eq!(
        convergence_2a610(
            &mut host,
            &mut stack,
            [ONE, 0, 0],
            &mut direction,
            &mut 0x1f80,
            &mut 0
        ),
        Ok(true)
    );
    assert_eq!(direction, [0xbc23_d800, 0x3f7f_f980, 0]);
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use std::{path::Path, process::Command};
    let exe = std::env::var_os("FPARKAN_CONTROL_WEAPON_CONVERGENCE_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/control-weapon-convergence/control-weapon-convergence.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root).arg("--stdio");
    crate::oracle::standalone_results(command, REQUEST, RESULT, inputs)
}

#[test]
#[ignore = "requires the x86 control-weapon-convergence.exe and GOG DLLs"]
fn branch_vectors_match_original() {
    let inputs: Vec<_> = NATIVE.iter().map(|case| packet(case.input)).collect();
    for ((case, mut actual), (_, expected)) in
        NATIVE.iter().zip(inputs.clone()).zip(original(&inputs))
    {
        run_packet(&mut actual);
        compare_output(&actual[REQUEST..], &expected[REQUEST..], case.name);
    }
}

#[test]
#[ignore = "requires the x86 control-weapon-convergence.exe and GOG DLLs"]
fn generated_inputs_match_original() {
    use crate::property;
    use proptest::prelude::*;
    let word = || {
        prop_oneof![
            3 => any::<u32>(),
            4 => proptest::sample::select(vec![
                0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
                0x3f00_0000, ONE, 0xbf80_0000, 0x4000_0000, 0x41a0_0000,
                MINIMUM, 0x4348_0000, 0x7f7f_ffff, 0x7f80_0000, 0xff80_0000,
                0x7fc1_2345, 0xffa5_4321,
            ]),
            4 => (any::<u32>(), 120_u32..=139).prop_map(|(bits, exp)| (bits & 0x807f_ffff) | (exp << 23)),
        ]
    };
    let vector = || {
        prop_oneof![
            5 => proptest::array::uniform3(word()),
            2 => (word(), word(), proptest::sample::select(vec![0, 0x8000_0000]))
                .prop_map(|(x, y, z)| [x, y, z]),
            3 => proptest::sample::select(NATIVE.iter().map(|c| c.input.sight).collect::<Vec<_>>()),
        ]
    };
    property::compare(
        "Control.dll RVA 0x2a610",
        property::seed(0x2a610),
        1024,
        (
            vector(),
            vector(),
            vector(),
            vector(),
            vector(),
            proptest::sample::select(vec![0, 1, 2, 0x100, u32::MAX]),
            proptest::sample::select(vec![0x1f80, 0x1fa0, 0x9f80, 0x9fa0]),
            0_u32..3,
        ),
        |(muzzle, origin, sight, initial_direction, hit, ray_eax, mxcsr, mode)| {
            packet(Input {
                muzzle,
                origin,
                sight,
                initial_direction,
                hit,
                ray_eax,
                mxcsr,
                mode,
            })
        },
        original,
        run_packet,
    );
}
