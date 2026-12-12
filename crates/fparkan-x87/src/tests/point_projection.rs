use std::ops::Range;

use crate::{
    behavior, iron3d,
    ngi32::point::{transform_1cef0, transform_1d090, transform_1f850, transform_24180},
    oracle::compare_abi,
    terrain,
};

use self::Expected::{ByInstructionSet, ByModule, Same};

type Packet = [u32; 62];
type Matrix = [u32; 12];
type Point = [u32; 3];
type Input = (Matrix, Point);
type Transform = fn(&Matrix, &mut Point, bool);
type Projection = fn(&[u32; 40], &Matrix, &Point, &mut Point, Transform, bool) -> u32;

enum Expected<T> {
    Same(T),
    ByInstructionSet { x87: T, sse: T },
    ByModule { behavior: T, terrain_and_iron3d: T },
}

impl<T> Expected<T> {
    fn for_run(self, module: &str, sse: bool) -> T {
        match self {
            Same(result) => result,
            ByInstructionSet { sse: result, .. } if sse => result,
            ByInstructionSet { x87, .. } => x87,
            ByModule { behavior, .. } if module == BEHAVIOR_DLL => behavior,
            ByModule {
                terrain_and_iron3d, ..
            } => terrain_and_iron3d,
        }
    }
}

// GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
const TRANSFORMS: [(u32, Transform, bool); 4] = [
    (0x24180, transform_24180, false),
    (0x1f850, transform_1f850, false),
    (0x1d090, transform_1d090, true),
    (0x1cef0, transform_1cef0, true),
];
const BEHAVIOR_DLL: &str = "Behavior.dll";
const PROJECTIONS: [(&str, u32, u32, Projection); 3] = [
    // GOG SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
    (
        "Terrain.dll",
        0x55e80,
        0x640f8,
        terrain::projection::project_point,
    ),
    // GOG SHA-256 ddfbdbde07832358fe6e35e01c8dba9b58e7313789498b6049ed51d4ed9baf99.
    (BEHAVIOR_DLL, 0x433d0, 0x590fc, behavior::project_point),
    // GOG SHA-256 d1dc4ea8535e2069b0a05c9e8be2724dd438ba44cca7a83007d8b2e50f9e35fa.
    ("iron3d.dll", 0xcd150, 0xe4180, iron3d::project_point),
];
const DEFAULT_MXCSR: u32 = 0x1f80;
const FTZ_MXCSR: u32 = 0x9f80;
const UNWRITTEN: Point = [0x1111_1111, 0x2222_2222, 0x3333_3333];

const MATRIX: Range<usize> = 0..12;
const POINT: Range<usize> = 12..15;
const CAMERA: Range<usize> = 16..56;
const OUTPUT: Range<usize> = 56..59;
const TRANSFORM_RVA: usize = 59;
const MXCSR: usize = 60;

const ONE: u32 = 0x3f80_0000;
const INDEFINITE: u32 = 0xffc0_0000;
const IDENTITY: Matrix = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0];
const SUBNORMAL: Input = (IDENTITY, [1, 0x8000_0001, 0x007f_ffff]);

// The first three inputs were captured with both entry points.
#[rustfmt::skip]
const SHARED: [Input; 3] = [
    (IDENTITY, [0x40a0_0000, 0xbf80_0000, 0x4000_0000]),
    ([
        0, ONE, 0, 0x4040_0000,
        0, 0, 0xbf80_0000, 0xc080_0000,
        ONE, 0, 0, 0x4120_0000,
    ], [0x40a0_0000, 0xc000_0000, 0x4160_0000]),
    ([
        0x3f36_5c49, 0xbe80_0000, 0x3f00_0000, 0xbdfc_d6e9,
        0xbea4_5a1d, 0xbf8c_cccd, 0x3e19_999a, 0x4116_6666,
        0x3de3_53f8, 0x3f99_999a, 0x3f4c_cccd, 0xc0b5_b98c,
    ], [0x4145_87e7, 0x3f00_0000, 0xc0d8_e37e]),
];

#[rustfmt::skip]
const TRANSFORM_VECTORS: [(Input, u32, Expected<Point>); 11] = [
    // Input, MXCSR, captured point bits. EAX is normalized to zero.
    (SHARED[0], DEFAULT_MXCSR, Same(SHARED[0].1)),
    (SHARED[1], DEFAULT_MXCSR, Same([0x4080_0000, 0x4000_0000, 0xc000_0000])),
    (SHARED[2], DEFAULT_MXCSR, Same([0x4139_e04c, 0x40ab_548e, 0x4080_a7b5])),
    ((IDENTITY, [0x8000_0000, 0, 0x8000_0000]), DEFAULT_MXCSR, Same([0; 3])),
    (SUBNORMAL, DEFAULT_MXCSR, Same(SUBNORMAL.1)),
    (SUBNORMAL, FTZ_MXCSR, ByInstructionSet { x87: SUBNORMAL.1, sse: [0; 3] }),
    (([
        0x4000_0000, ONE, 0xc000_0000, 0,
        0x4000_0000, 0xbf80_0000, 0xc000_0000, 0,
        0, 0, ONE, 0,
    ], [0x7f7f_ffff, 0xff7f_ffff, 0]), DEFAULT_MXCSR, ByInstructionSet {
        x87: [0, 0x7f80_0000, 0],
        sse: [INDEFINITE, 0x7f80_0000, INDEFINITE],
    }),
    ((IDENTITY, [0x7fa0_1234, 0x7fc0_0015, 0xffc0_5678]), DEFAULT_MXCSR, Same([0x7fe0_1234; 3])),
    ((IDENTITY, [0x7f80_0000, 0xff80_0000, 0]), DEFAULT_MXCSR, Same([INDEFINITE; 3])),
    (([
        ONE, 0x3f00_0000, 0, 0,
        0, 0x3e80_0000, 0, 0,
        0, ONE, ONE, 0,
    ], [ONE, 0x0080_0000, 0]), FTZ_MXCSR, Same([ONE, 0x3f00_0000, 0])),
    (([
        0x3e80_0000, 0x3e80_0000, 0x3e80_0000, 0xff7f_ffff,
        0, 0xbe80_0000, 0, 0,
        0, 0, ONE, 0,
    ], [0x7f7f_ffff, 0x7f7f_ffff, 0]), DEFAULT_MXCSR, ByInstructionSet {
        x87: [0x7eff_ffff, 0x7e7f_ffff, 0x7eff_ffff],
        sse: [0x7f80_0000; 3],
    }),
];

const NEAR: u32 = 0x3f00_0000;
const FAR: u32 = 0x42c8_0000;
const SCALE: u32 = 0x3f33_3333;
const CAMERA_FIELDS: [u32; 3] = [NEAR, FAR, SCALE];
const CLIP_Y: u32 = 0x4180_0000;
const CLIP_Z: u32 = 0xc0e0_0000;
const UNIT_DEPTH: Input = (IDENTITY, [ONE, 0x4000_0000, 0x4040_0000]);
const SUBNORMAL_DEPTH: Input = (IDENTITY, [0x007f_ffff, 1, 1]);
const CLIPPED: (u32, Point) = (0, UNWRITTEN);
const FAR_BOUNDARY: (u32, Point) = (1, [0x439a_4924, 0x43a5_0000, 0x3f60_0000]);
const SUBNORMAL_PROJECTED: (u32, Point) = (1, [0x43c7_fffe, 0x4395_fffe, 0x3f5f_ffff]);

type ProjectionVector = (Input, [u32; 3], u32, Expected<(u32, Point)>);

#[rustfmt::skip]
const PROJECTION_VECTORS: [ProjectionVector; 18] = [
    // Input, camera words at offsets +0x50 / +0x54 / +0x98, MXCSR, EAX and output.
    (SHARED[0], CAMERA_FIELDS, DEFAULT_MXCSR, Same((1, [0x4400_9249, 0x4300_9249, 0x3f4d_ab18]))),
    (SHARED[1], CAMERA_FIELDS, DEFAULT_MXCSR, Same((1, [0x42e4_9248, 0x4400_9249, 0x3f48_d81f]))),
    (SHARED[2], CAMERA_FIELDS, DEFAULT_MXCSR, Same((1, [0x4308_a4fc, 0x4317_ae5c, 0x3f58_a8e4]))),
    ((IDENTITY, [NEAR - 1, CLIP_Y, CLIP_Z]), CAMERA_FIELDS, DEFAULT_MXCSR, Same(CLIPPED)),
    ((IDENTITY, [NEAR, CLIP_Y, CLIP_Z]), CAMERA_FIELDS, DEFAULT_MXCSR, Same((1, [0xc68b_bb6e, 0x45c4_e000, 0x3e00_0000]))),
    ((IDENTITY, [NEAR + 1, CLIP_Y, CLIP_Z]), CAMERA_FIELDS, DEFAULT_MXCSR, Same((1, [0xc68b_bb6d, 0x45c4_dffe, 0x3e00_0006]))),
    ((IDENTITY, [FAR - 1, CLIP_Y, CLIP_Z]), CAMERA_FIELDS, DEFAULT_MXCSR, Same(FAR_BOUNDARY)),
    ((IDENTITY, [FAR, CLIP_Y, CLIP_Z]), CAMERA_FIELDS, DEFAULT_MXCSR, Same(FAR_BOUNDARY)),
    ((IDENTITY, [FAR + 1, CLIP_Y, CLIP_Z]), CAMERA_FIELDS, DEFAULT_MXCSR, Same(CLIPPED)),
    ((IDENTITY, [0x7fc0_1234, CLIP_Y, CLIP_Z]), CAMERA_FIELDS, DEFAULT_MXCSR, ByModule {
        behavior: CLIPPED,
        terrain_and_iron3d: (1, [0x7fc0_1234; 3]),
    }),
    (UNIT_DEPTH, [0x7fc0_1234, FAR, SCALE], DEFAULT_MXCSR, ByModule {
        behavior: CLIPPED,
        terrain_and_iron3d: (1, [0xc439_b6dc, 0xc476_6db8, 0x7fc0_1234]),
    }),
    (UNIT_DEPTH, [NEAR, 0x7fc0_2345, SCALE], DEFAULT_MXCSR, Same((1, [0xc439_b6dc, 0xc476_6db8, 0x7fc0_2345]))),
    (UNIT_DEPTH, [ONE, ONE, SCALE], DEFAULT_MXCSR, Same((1, [0xc439_b6dc, 0xc476_6db8, INDEFINITE]))),
    (UNIT_DEPTH, [NEAR, FAR, 0], DEFAULT_MXCSR, Same((1, [0xff80_0000, 0xff80_0000, 0x3f00_7b80]))),
    ((IDENTITY, [0; 3]), [0, FAR, SCALE], DEFAULT_MXCSR, Same((1, [INDEFINITE; 3]))),
    // SSE with FTZ turns the subnormal depth into zero, below the near plane.
    (SUBNORMAL_DEPTH, [1, FAR, SCALE], FTZ_MXCSR, ByInstructionSet { x87: SUBNORMAL_PROJECTED, sse: CLIPPED }),
    (SUBNORMAL_DEPTH, [1, FAR, SCALE], DEFAULT_MXCSR, Same(SUBNORMAL_PROJECTED)),
    (UNIT_DEPTH, [0x4000_0000, 0xc000_0000, SCALE], DEFAULT_MXCSR, Same(CLIPPED)),
];

fn input_packet((matrix, point): Input, camera_fields: [u32; 3], rva: u32, mxcsr: u32) -> Packet {
    let [near, far, scale] = camera_fields;
    let mut packet = [0xa5a5_a5a5; 62];
    packet[MATRIX].copy_from_slice(&matrix);
    packet[POINT].copy_from_slice(&point);
    packet[15] = 0xaabb_ccdd;
    packet[16] = 0; // The oracle supplies and then normalizes the camera matrix pointer.
    packet[36..45].copy_from_slice(&[
        near,
        far,
        ONE,
        0x3b23_d70a,
        0x3b5a_740e,
        0x43c8_0000,
        0x4396_0000,
        0x3e00_0000,
        0x3f60_0000,
    ]);
    packet[54] = scale;
    packet[OUTPUT].copy_from_slice(&UNWRITTEN);
    packet[TRANSFORM_RVA] = rva;
    packet[MXCSR] = mxcsr;
    packet[61] = 0xdead_beef;
    packet
}

fn apply_transform(packet: &mut Packet, transform: Transform) -> u32 {
    let ftz = packet[MXCSR] == FTZ_MXCSR;
    let (matrix, rest) = packet.split_at_mut(POINT.start);
    transform(
        (&*matrix).try_into().unwrap(),
        (&mut rest[..3]).try_into().unwrap(),
        ftz,
    );
    0
}

fn apply_projection(packet: &mut Packet, project_point: Projection, transform: Transform) -> u32 {
    let ftz = packet[MXCSR] == FTZ_MXCSR;
    let (input, rest) = packet.split_at_mut(OUTPUT.start);
    project_point(
        (&input[CAMERA]).try_into().unwrap(),
        (&input[MATRIX]).try_into().unwrap(),
        (&input[POINT]).try_into().unwrap(),
        (&mut rest[..3]).try_into().unwrap(),
        transform,
        ftz,
    )
}

#[test]
fn transforms_match_captured_results() {
    for (rva, transform, sse) in TRANSFORMS {
        for (index, (input, mxcsr, captured)) in TRANSFORM_VECTORS.into_iter().enumerate() {
            let output = captured.for_run("Ngi32.dll", sse);
            let mut packet = input_packet(input, CAMERA_FIELDS, rva, mxcsr);
            let mut expected = packet;
            expected[POINT].copy_from_slice(&output);
            let eax = apply_transform(&mut packet, transform);
            assert_eq!((eax, packet), (0, expected), "RVA {rva:#x}, vector {index}");
        }
    }
}

#[test]
fn projection_matches_captured_results() {
    for (module, entry, _, project_point) in PROJECTIONS {
        for (rva, transform, sse) in TRANSFORMS {
            for (index, (input, camera, mxcsr, captured)) in
                PROJECTION_VECTORS.into_iter().enumerate()
            {
                let (expected_eax, output) = captured.for_run(module, sse);
                let mut packet = input_packet(input, camera, rva, mxcsr);
                let mut expected = packet;
                expected[OUTPUT].copy_from_slice(&output);
                let eax = apply_projection(&mut packet, project_point, transform);
                assert_eq!(
                    (eax, packet),
                    (expected_eax, expected),
                    "{module} RVA {entry:#x}, transform {rva:#x}, vector {index}",
                );
            }
        }
    }
}

fn encode(packet: Packet) -> Vec<u8> {
    packet.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn run_on_bytes(bytes: &mut [u8], apply: impl FnOnce(&mut Packet) -> u32) -> u32 {
    let mut packet =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    let eax = apply(&mut packet);
    for (dest, word) in bytes.chunks_exact_mut(4).zip(packet) {
        dest.copy_from_slice(&word.to_le_bytes());
    }
    eax
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn transforms_match_original() {
    for (rva, transform, _) in TRANSFORMS {
        let inputs: Vec<_> = TRANSFORM_VECTORS
            .into_iter()
            .map(|(input, mxcsr, _)| encode(input_packet(input, CAMERA_FIELDS, rva, mxcsr)))
            .collect();
        compare_abi(
            "Ngi32.dll",
            rva,
            0x3a058,
            "pointprojection",
            &inputs,
            |bytes| run_on_bytes(bytes, |packet| apply_transform(packet, transform)),
        );
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn projection_matches_original() {
    let inputs: Vec<_> = TRANSFORMS
        .into_iter()
        .flat_map(|(rva, _, _)| {
            PROJECTION_VECTORS
                .into_iter()
                .map(move |(input, camera, mxcsr, _)| {
                    encode(input_packet(input, camera, rva, mxcsr))
                })
        })
        .collect();
    for (module, entry, memory_rva, project_point) in PROJECTIONS {
        compare_abi(
            module,
            entry,
            memory_rva,
            "pointprojection",
            &inputs,
            |bytes| {
                run_on_bytes(bytes, |packet| {
                    let &(_, transform, _) = TRANSFORMS
                        .iter()
                        .find(|(rva, _, _)| *rva == packet[TRANSFORM_RVA])
                        .unwrap();
                    apply_projection(packet, project_point, transform)
                })
            },
        );
    }
}
