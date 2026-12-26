use super::super::tests::Host;
use super::super::{MeshScanNodeEvent, SlotId};
use super::{node_sphere_15b60, sphere_scale_active_0e3e0, NodeSphereQuery};
use crate::NodeId;
use fparkan_x87::X87Stack;

const REQUEST: usize = 212;
const RESPONSE: usize = 104;
const IDENTITY: [u32; 16] = [
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
];
const SPECIAL: [u32; 18] = [
    0,
    0x8000_0000,
    1,
    0x8000_0001,
    0x007f_ffff,
    0x0080_0000,
    0x3f00_0000,
    0x3f80_0000,
    0xbf80_0000,
    0x4000_0000,
    0xc000_0000,
    0x7f7f_ffff,
    0xff7f_ffff,
    0x7f80_0000,
    0xff80_0000,
    0x7fc1_2345,
    0x7f80_1234,
    0xffc5_6789,
];

fn hash(seed: u32, index: u32) -> u32 {
    let mut x = seed ^ index.wrapping_mul(0x9e37_79b9);
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    x
}

fn encode(words: impl IntoIterator<Item = u32>) -> Vec<u8> {
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn sphere_case(seed: u32) -> (Vec<u8>, Vec<u8>) {
    let pick = |i| {
        let x = hash(seed, i);
        if seed & 3 == 0 {
            [0, 0x3f80_0000, 0xbf80_0000, 0x4000_0000][(x & 3) as usize]
        } else if seed & 3 == 1 {
            SPECIAL[x as usize % SPECIAL.len()]
        } else {
            (x & 0x807f_ffff) | ((120 + ((x >> 24) % 16)) << 23)
        }
    };
    let flags = (hash(seed, 1) & !1) | u32::from(seed & 7 == 0);
    let scale_active = seed & 8 != 0;
    let axis = (seed >> 4) % 3;
    let scale = if seed & 3 == 0 {
        [0x3f80_0000; 3]
    } else {
        std::array::from_fn(|i| pick(10 + i as u32))
    };
    let origin = std::array::from_fn(|i| pick(20 + i as u32));
    let world = if seed & 4 == 0 {
        IDENTITY
    } else {
        std::array::from_fn(|i| pick(30 + i as u32))
    };
    let sphere: [u32; 4] = std::array::from_fn(|i| pick(50 + i as u32));
    let mut stack = X87Stack::EMPTY;
    if seed & 0x10 != 0 {
        stack.fld_m32(0x3f80_0000);
    }
    let mxcsr = 0x1f80 | ((seed & 3) << 13);
    let mut request = encode(
        [flags, u32::from(scale_active), axis]
            .into_iter()
            .chain(scale)
            .chain(origin)
            .chain(world)
            .chain(sphere)
            .chain([
                0x007f,
                u32::from(stack.status),
                u32::from(stack.tags),
                mxcsr,
            ]),
    );
    request.extend_from_slice(stack.st.as_flattened());
    assert_eq!(request.len(), REQUEST);
    let mut host = Host::new(seed);
    host.flags[0] = flags;
    host.world = world;
    host.model.slots[0].sphere_center = [sphere[0], sphere[1], sphere[2]].map(f32::from_bits);
    host.model.slots[0].sphere_radius = f32::from_bits(sphere[3]);
    let active = sphere_scale_active_0e3e0(scale, &mut stack);
    let event = MeshScanNodeEvent {
        ordinal: 0,
        node: NodeId(0),
        slot: SlotId(0),
    };
    let hit = node_sphere_15b60(
        &host,
        event,
        &NodeSphereQuery {
            scale,
            scale_active,
            origin,
            axis,
        },
        &mut stack,
    )
    .unwrap();
    let mut reply = encode([
        u32::from(hit),
        u32::from(active),
        0x007f,
        u32::from(stack.status),
        u32::from(stack.tags),
        mxcsr,
    ]);
    reply.extend_from_slice(stack.st.as_flattened());
    assert_eq!(reply.len(), RESPONSE);
    (request, reply)
}

#[test]
fn early_flags_and_boundaries() {
    let mut host = Host::new(0);
    let event = MeshScanNodeEvent {
        ordinal: 0,
        node: NodeId(0),
        slot: SlotId(0),
    };
    let mut stack = X87Stack::EMPTY;
    host.flags[0] = 1;
    let query = NodeSphereQuery {
        scale: [0; 3],
        scale_active: true,
        origin: [0; 3],
        axis: u32::MAX,
    };
    assert!(!node_sphere_15b60(&host, event, &query, &mut stack).unwrap());
    assert_eq!(stack, X87Stack::EMPTY);
    host.flags[0] = 0;
    host.world = IDENTITY;
    host.model.slots[0].sphere_center = [0.0; 3];
    host.model.slots[0].sphere_radius = 1.0;
    for axis in 0..3 {
        let query = NodeSphereQuery {
            scale: [0x3f80_0000; 3],
            scale_active: false,
            origin: [0x3f80_0000, 0, 0],
            axis,
        };
        assert!(node_sphere_15b60(&host, event, &query, &mut stack).unwrap());
    }
    assert!(!sphere_scale_active_0e3e0(
        [0x7fc0_0000, 0x3f80_0000, 0x3f80_0000],
        &mut stack
    ));
    assert!(sphere_scale_active_0e3e0(
        [0x7fc0_0000, 0x4000_0000, 0x3f80_0000],
        &mut stack
    ));
}

#[test]
#[ignore = "requires the x86 AniMesh collision-ray fixture and GOG installation"]
fn native_sphere() {
    use crate::oracle;
    use std::{path::PathBuf, process::Command};
    let exe = std::env::var_os("FPARKAN_ANIMESH_COLLISION_RAY_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh_collision_ray.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command
        .arg(PathBuf::from(root).join("AniMesh.dll"))
        .arg("--sphere");
    let cases: Vec<_> = (0..4096).map(sphere_case).collect();
    let packets: Vec<_> = cases
        .iter()
        .map(|(request, _)| {
            let mut packet = request.clone();
            packet.resize(REQUEST + RESPONSE, 0);
            packet
        })
        .collect();
    let native = oracle::standalone_results(command, REQUEST, RESPONSE, &packets);
    for (seed, ((_, actual), (_, original))) in cases.iter().zip(native).enumerate() {
        let expected = &original[REQUEST..];
        if let Some(i) = actual.iter().zip(expected).position(|(a, b)| a != b) {
            panic!(
                "AniMesh 15b60 seed {seed:#x}, byte {i}: Rust {:02x}, native {:02x}",
                actual[i], expected[i]
            );
        }
    }
}
