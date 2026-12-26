use crate::{
    animesh::{normal_scale, visit_triangle, TriangleQuery},
    oracle::compare_abi,
};

mod properties;

const UNWRITTEN: u32 = 0xa5a5_a5a5;
const CURRENT: [u32; 4] = [0x1111_1111, 0x2222_2222, 0x3333_3333, 0x4444_4444];
const INITIAL_VERTEX_PTRS: [u32; 3] = [0x10, 0x20, 0x30];
const VERTEX_BASE: u32 = 0x100;
const UP: [f32; 3] = [0.0, 1.0, 0.0];
const DOWN: [f32; 3] = [0.0, -1.0, 0.0];
const RESIDUAL_Y: u32 = 0x3380_0000;
const HIT_POINT: [u32; 3] = [0, RESIDUAL_Y, 0];
const HIT_DISTANCE: u32 = 0x3f7f_fffe;
const SMALL: f32 = f32::from_bits(0x1780_0000); // 2^-80
const LARGE: f32 = f32::from_bits(0x6780_0000); // 2^80
const NAN: u32 = 0x7fc1_2345;
const INDEFINITE: u32 = 0xffc0_0000;

struct Case {
    flags: u16,
    packed: [i16; 3],
    vertices: [[f32; 3]; 3],
    indices: [u16; 3],
    start: [f32; 3],
    end: [f32; 3],
    limit: f32,
    plane: [u32; 4],
    vertex_ptrs: [u32; 3],
    hit: Option<([u32; 3], u32)>, // Position and squared distance bits.
}

const FORWARD_HIT: Case = Case {
    flags: 0,
    packed: [0, i16::MAX, 0],
    vertices: [[-1.0, 0.0, -1.0], [0.0, 0.0, 1.0], [1.0, 0.0, -1.0]],
    indices: [0, 1, 2],
    start: UP,
    end: DOWN,
    limit: f32::MAX,
    plane: [0, 0x3f80_0000, 0, 0x8000_0000],
    vertex_ptrs: [0x100, 0x10c, 0x118],
    hit: Some((HIT_POINT, HIT_DISTANCE)),
};

// GOG AniMesh.dll RVA 0x11090.
// SHA-256 65659bf67f20e5be77d67a5b2f59968f61b94293143807fa59ca451c560c4f7e.
const CAPTURED: [Case; 30] = [
    FORWARD_HIT,
    // A back-face crossing is accepted only for a two-sided triangle.
    Case {
        start: DOWN,
        end: UP,
        vertex_ptrs: INITIAL_VERTEX_PTRS,
        hit: None,
        ..FORWARD_HIT
    },
    Case {
        flags: 2,
        start: DOWN,
        end: UP,
        hit: Some((HIT_POINT, 0x3f80_0000)),
        ..FORWARD_HIT
    },
    Case {
        flags: 2,
        ..FORWARD_HIT
    },
    Case {
        flags: 2,
        end: [1.0, 1.0, 0.0],
        vertex_ptrs: INITIAL_VERTEX_PTRS,
        hit: None,
        ..FORWARD_HIT
    },
    // Polygon rejection still writes the three vertex pointers.
    Case {
        start: [2.0, 1.0, 0.0],
        end: [2.0, -1.0, 0.0],
        hit: None,
        ..FORWARD_HIT
    },
    Case {
        limit: 0.5,
        hit: None,
        ..FORWARD_HIT
    },
    Case {
        limit: f32::from_bits(HIT_DISTANCE),
        ..FORWARD_HIT
    },
    Case {
        limit: f32::from_bits(0x7fc0_0123),
        ..FORWARD_HIT
    },
    Case {
        packed: [0; 3],
        plane: [0, 0, 0, 0x8000_0000],
        vertex_ptrs: INITIAL_VERTEX_PTRS,
        hit: None,
        ..FORWARD_HIT
    },
    Case {
        packed: [0, i16::MIN, 0],
        indices: [2, 1, 0],
        start: DOWN,
        end: UP,
        plane: [0, 0xbf80_0100, 0, 0x8000_0000],
        vertex_ptrs: [0x118, 0x10c, 0x100],
        hit: Some(([0, 0xb380_0000, 0], HIT_DISTANCE)),
        ..FORWARD_HIT
    },
    Case {
        indices: [1, 2, 0],
        vertex_ptrs: [0x10c, 0x118, 0x100],
        ..FORWARD_HIT
    },
    Case {
        start: [0.0, 3.0, 0.0],
        hit: Some(([0, 0x3480_0000, 0], 0x410f_ffff)),
        ..FORWARD_HIT
    },
    Case {
        start: [0.0, f32::from_bits(0x3480_0000), 0.0],
        hit: Some(([0, 0x2880_0000, 0], 0x297f_fffe)),
        ..FORWARD_HIT
    },
    Case {
        start: [0.0, 2.0, 0.0],
        hit: Some(([0; 3], 0x4080_0000)),
        ..FORWARD_HIT
    },
    Case {
        start: [0.0; 3],
        vertex_ptrs: INITIAL_VERTEX_PTRS,
        hit: None,
        ..FORWARD_HIT
    },
    Case {
        end: [f32::from_bits(NAN), -1.0, 0.0],
        hit: Some(([NAN; 3], NAN)),
        ..FORWARD_HIT
    },
    Case {
        start: [0.0, f32::from_bits(1), 0.0],
        end: [0.0; 3],
        hit: Some(([INDEFINITE; 3], INDEFINITE)),
        ..FORWARD_HIT
    },
    Case {
        start: [0.0, 1.0, -1.0],
        end: [0.0, -1.0, -1.0],
        hit: Some(([0, RESIDUAL_Y, 0xbf80_0000], HIT_DISTANCE)),
        ..FORWARD_HIT
    },
    Case {
        end: [0.0; 3],
        ..FORWARD_HIT
    },
    Case {
        start: [f32::from_bits(0x3080_0000), 1.0, 0.0],
        hit: Some(([0x3000_0000, RESIDUAL_Y, 0], HIT_DISTANCE)),
        ..FORWARD_HIT
    },
    Case {
        packed: [1234, i16::MAX, -3276],
        vertices: [[0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, -1.0]],
        start: [1.125, 1.875, 2.625],
        end: [-1.125, -1.875, -2.625],
        plane: [0x3d1a_4134, 0x3f80_0000, 0xbdcc_c19a, 0x8000_0000],
        hit: Some(([0; 3], 0x413a_c000)),
        ..FORWARD_HIT
    },
    Case {
        start: [0.0, LARGE, 0.0],
        end: [0.0, -LARGE, 0.0],
        limit: f32::INFINITY,
        hit: Some(([0, 0xe77f_e000, 0], f32::INFINITY.to_bits())),
        ..FORWARD_HIT
    },
    Case {
        start: [0.0, LARGE, 0.0],
        end: [0.0, -LARGE, 0.0],
        hit: None,
        ..FORWARD_HIT
    },
    Case {
        start: [0.0, SMALL, 0.0],
        end: [0.0, -SMALL, 0.0],
        limit: 0.0,
        hit: Some((
            [INDEFINITE, f32::INFINITY.to_bits(), INDEFINITE],
            INDEFINITE,
        )),
        ..FORWARD_HIT
    },
    // The positive extended-range square can exceed zero before rounding to zero.
    Case {
        start: [0.0, SMALL, 0.0],
        limit: 0.0,
        hit: None,
        ..FORWARD_HIT
    },
    Case {
        start: [0.0, SMALL, 0.0],
        limit: 1.0,
        hit: Some(([0, 0x0b80_0000, 0], 0)),
        ..FORWARD_HIT
    },
    // The Z, Y, X addition order is visible when the two smaller squares add up.
    Case {
        start: [1.0, 0.0002, 0.0002],
        end: [-1.0, -0.0002, -0.0002],
        limit: 1.0,
        hit: None,
        ..FORWARD_HIT
    },
    Case {
        start: [1.0, 0.0002, 0.0002],
        end: [-1.0, -0.0002, -0.0002],
        limit: 100.0,
        hit: Some(([0; 3], 0x3f80_0001)),
        ..FORWARD_HIT
    },
    Case {
        start: [0.0002, 0.0002, 1.0],
        end: [-0.0002, -0.0002, -1.0],
        limit: 100.0,
        hit: Some(([0; 3], 0x3f80_0000)),
        ..FORWARD_HIT
    },
];

fn read_words<const N: usize>(packet: &[u8], offset: usize) -> [u32; N] {
    std::array::from_fn(|index| {
        let start = offset + 4 * index;
        u32::from_le_bytes(packet[start..start + 4].try_into().unwrap())
    })
}

fn read_halfwords(packet: &[u8], offset: usize) -> [u16; 3] {
    std::array::from_fn(|index| {
        let start = offset + 2 * index;
        u16::from_le_bytes(packet[start..start + 2].try_into().unwrap())
    })
}

fn write_words(packet: &mut [u8], offset: usize, words: &[u32]) {
    for (slot, word) in packet[offset..].chunks_exact_mut(4).zip(words) {
        slot.copy_from_slice(&word.to_le_bytes());
    }
}

fn write_halfwords(packet: &mut [u8], offset: usize, words: [u16; 3]) {
    for (slot, word) in packet[offset..].chunks_exact_mut(2).zip(words) {
        slot.copy_from_slice(&word.to_le_bytes());
    }
}

fn input_packet(case: &Case) -> Vec<u8> {
    let mut packet = vec![0xa5; 0x12c];
    write_words(&mut packet, 0x0c, &[0xdc, 0xf0, VERTEX_BASE, 0x124]);
    write_words(&mut packet, 0x1c, &CURRENT);
    write_words(&mut packet, 0x2c, &INITIAL_VERTEX_PTRS);
    write_words(&mut packet, 0xa0, &case.start.map(f32::to_bits));
    write_words(&mut packet, 0xac, &case.end.map(f32::to_bits));
    write_words(&mut packet, 0xd8, &[case.limit.to_bits()]);
    write_words(&mut packet, 0xdc, &[u32::from(case.flags)]);
    write_halfwords(
        &mut packet,
        0xf8,
        case.packed.map(|component| component as u16),
    );
    for (index, vertex) in case.vertices.iter().enumerate() {
        write_words(&mut packet, 0x100 + 12 * index, &vertex.map(f32::to_bits));
    }
    write_halfwords(&mut packet, 0x124, case.indices);
    packet
}

fn visit(packet: &mut [u8]) -> u32 {
    let mut query = TriangleQuery {
        vertex_base: read_words::<1>(packet, 0x14)[0],
        current: read_words(packet, 0x1c),
        vertex_ptrs: read_words(packet, 0x2c),
        plane: read_words::<4>(packet, 0x38).map(f32::from_bits),
        start: read_words::<3>(packet, 0xa0).map(f32::from_bits),
        end: read_words::<3>(packet, 0xac).map(f32::from_bits),
        hit: read_words(packet, 0xb8),
        position: read_words::<3>(packet, 0xcc).map(f32::from_bits),
        distance_squared: f32::from_bits(read_words::<1>(packet, 0xd8)[0]),
    };
    let flags = read_words::<1>(packet, 0xdc)[0] as u16;
    let packed = read_halfwords(packet, 0xf8).map(|value| value as i16);
    let vertices: [[f32; 3]; 3] = std::array::from_fn(|index| {
        read_words::<3>(packet, 0x100 + 12 * index).map(f32::from_bits)
    });
    let indices = read_halfwords(packet, 0x124);
    let result = visit_triangle(
        &mut query,
        flags,
        packed,
        normal_scale(),
        &vertices,
        indices,
    );
    write_words(packet, 0x14, &[query.vertex_base]);
    write_words(packet, 0x1c, &query.current);
    write_words(packet, 0x2c, &query.vertex_ptrs);
    write_words(packet, 0x38, &query.plane.map(f32::to_bits));
    write_words(packet, 0xa0, &query.start.map(f32::to_bits));
    write_words(packet, 0xac, &query.end.map(f32::to_bits));
    write_words(packet, 0xb8, &query.hit);
    write_words(packet, 0xcc, &query.position.map(f32::to_bits));
    write_words(packet, 0xd8, &[query.distance_squared.to_bits()]);
    u32::from(result)
}

#[test]
fn visit_triangle_matches_captured_results() {
    for (index, case) in CAPTURED.iter().enumerate() {
        let mut packet = input_packet(case);
        let result = visit(&mut packet);
        assert_eq!(
            result,
            u32::from(case.hit.is_some()),
            "vector {}",
            index + 1
        );
        assert_eq!(
            read_words::<3>(&packet, 0x2c),
            case.vertex_ptrs,
            "vector {}",
            index + 1
        );
        assert_eq!(
            read_words::<4>(&packet, 0x38),
            case.plane,
            "vector {}",
            index + 1
        );

        let (hit, position, distance) = match case.hit {
            Some((position, distance)) => {
                let [first, second, third, fourth] = CURRENT;
                ([0, first, second, third, fourth], position, distance)
            }
            None => ([UNWRITTEN; 5], [UNWRITTEN; 3], case.limit.to_bits()),
        };
        assert_eq!(read_words::<5>(&packet, 0xb8), hit, "vector {}", index + 1);
        assert_eq!(
            read_words::<3>(&packet, 0xcc),
            position,
            "vector {}",
            index + 1
        );
        assert_eq!(
            read_words::<1>(&packet, 0xd8)[0],
            distance,
            "vector {}",
            index + 1
        );
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn visit_triangle_matches_original() {
    let packets = CAPTURED.each_ref().map(input_packet);
    compare_abi(
        "AniMesh.dll",
        0x11090,
        0x200e4,
        "anitriangle",
        &packets,
        visit,
    );
}
