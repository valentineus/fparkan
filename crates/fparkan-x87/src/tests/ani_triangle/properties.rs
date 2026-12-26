use proptest::prelude::*;

use super::{input_packet, visit, Case, FORWARD_HIT};
use crate::{oracle, property};

#[derive(Clone, Copy, Debug)]
enum Edge {
    On,
    InsideUlp,
    OutsideUlp,
    InsideEpsilon,
    OutsideEpsilon,
    Inside,
    Outside,
    OppositeOn,
    OppositeInside,
    OppositeOutside,
}

#[derive(Clone, Copy, Debug)]
enum Path {
    Cross,
    Above,
    Below,
    StartOnPlane,
    EndOnPlane,
}

#[derive(Debug)]
struct Geometry {
    slope: (i16, i16),
    normal: i16,
    exponent: i32,
    translation: [i8; 3],
    axis: usize,
    first_vertex: u16,
    x_quarters: u8,
    edge: Edge,
    path: Path,
    heights: (u8, u8),
    reverse: bool,
    flags: u16,
    two_sided: bool,
}

fn geometry() -> impl Strategy<Value = Geometry> {
    let slope = prop::sample::select(vec![(-2, 1), (-1, 1), (-1, 2), (1, 2), (1, 1), (2, 1)]);
    let edge = prop_oneof![
        4 => Just(Edge::On),
        2 => Just(Edge::InsideUlp),
        2 => Just(Edge::OutsideUlp),
        3 => Just(Edge::InsideEpsilon),
        3 => Just(Edge::OutsideEpsilon),
        4 => Just(Edge::Inside),
        3 => Just(Edge::Outside),
        2 => Just(Edge::OppositeOn),
        2 => Just(Edge::OppositeInside),
        2 => Just(Edge::OppositeOutside),
    ];
    let path = prop_oneof![
        8 => Just(Path::Cross),
        2 => Just(Path::Above),
        2 => Just(Path::Below),
        1 => Just(Path::StartOnPlane),
        1 => Just(Path::EndOnPlane),
    ];
    (
        (
            slope,
            prop_oneof![Just(16383_i16), 1_i16..=16383],
            -4_i32..=5,
            prop::array::uniform3(-8_i8..=8),
            0_usize..3,
            0_u16..3,
        ),
        (
            1_u8..=3,
            edge,
            path,
            (1_u8..=8, 1_u8..=8),
            any::<bool>(),
            any::<u16>(),
            any::<bool>(),
        ),
    )
        .prop_map(
            |(
                (slope, normal, exponent, translation, axis, first_vertex),
                (x_quarters, edge, path, heights, reverse, flags, two_sided),
            )| Geometry {
                slope,
                normal,
                exponent,
                translation,
                axis,
                first_vertex,
                x_quarters,
                edge,
                path,
                heights,
                reverse,
                flags,
                two_sided,
            },
        )
}

fn rotate<T: Copy>(value: [T; 3], axis: usize) -> [T; 3] {
    std::array::from_fn(|index| value[(index + axis) % 3])
}

fn geometry_packet(g: Geometry) -> Vec<u8> {
    // All ordinary coordinates are binary fractions. The edge is displaced by
    // its own ULP or a representable fraction of the triangle width.
    let w = f32::from_bits(((127 + g.exponent) as u32) << 23);
    let (dy, dx) = g.slope;
    let mut origin = g.translation.map(|n| f32::from(n) * w * 0.5);
    if origin[2] == 0.0 {
        origin[2] = w * 0.5;
    }
    let add = |local: [f32; 3]| std::array::from_fn(|i| origin[i] + local[i]);
    let vertices = [
        origin,
        add([0.0, 0.0, w]),
        add([f32::from(dx) * w, f32::from(dy) * w, 0.0]),
    ];
    let fraction = f32::from(g.x_quarters) * 0.25;
    let x = origin[0] + f32::from(dx) * w * fraction;
    let y = origin[1] + f32::from(dy) * w * fraction;
    let edge_z = origin[2];
    let opposite_z = origin[2] + (1.0 - fraction) * w;
    let epsilon = w * (1.0 / 262144.0);
    let z = match g.edge {
        Edge::On => edge_z,
        Edge::InsideUlp => edge_z.next_up(),
        Edge::OutsideUlp => edge_z.next_down(),
        Edge::InsideEpsilon => edge_z + epsilon,
        Edge::OutsideEpsilon => edge_z - epsilon,
        Edge::Inside => edge_z + w * 0.125,
        Edge::Outside => edge_z - w * 0.125,
        Edge::OppositeOn => opposite_z,
        Edge::OppositeInside => opposite_z - epsilon,
        Edge::OppositeOutside => opposite_z + epsilon,
    };
    let h1 = f32::from(g.heights.0) * w * 0.25;
    let h2 = f32::from(g.heights.1) * w * 0.25;
    let (a, b) = match g.path {
        Path::Cross => (y + h1, y - h2),
        Path::Above => (y + h1, y + h2),
        Path::Below => (y - h1, y - h2),
        Path::StartOnPlane => (y, y - h2),
        Path::EndOnPlane => (y + h1, y),
    };
    let (start, end) = if g.reverse { (b, a) } else { (a, b) };
    let packed = [-dy * g.normal, dx * g.normal, 0];
    let case = Case {
        flags: (g.flags & !2) | (u16::from(g.two_sided) << 1),
        packed: rotate(packed, g.axis),
        vertices: vertices.map(|vertex| rotate(vertex, g.axis)),
        indices: [
            g.first_vertex,
            (g.first_vertex + 1) % 3,
            (g.first_vertex + 2) % 3,
        ],
        start: rotate([x, start, z], g.axis),
        end: rotate([x, end, z], g.axis),
        ..FORWARD_HIT
    };
    input_packet(&case)
}

fn compare<S: Strategy>(cases: u32, strategy: S, encode: impl Fn(S::Value) -> Vec<u8>) {
    property::compare(
        "AniMesh.dll RVA 0x11090",
        property::seed(0x11090),
        cases,
        strategy,
        encode,
        |inputs| oracle::original_results("AniMesh.dll", 0x11090, 0x200e4, "anitriangle", inputs),
        visit,
    );
}

#[test]
#[ignore = "requires GOG AniMesh.dll and the x86 oracle"]
fn generated_geometry_matches_original() {
    compare(2048, geometry(), geometry_packet);
}

#[test]
#[ignore = "requires GOG AniMesh.dll and the x86 oracle"]
fn generated_distance_limits_match_original() {
    compare(
        1024,
        (
            -12_i32..=12,
            -1_i32..=1,
            (-8192_i16..=8192, -8192_i16..=8192),
            any::<bool>(),
            any::<bool>(),
        ),
        |(exponent, neighbor, (x, z), reverse, two_sided)| {
            // The captured +2 to -1 crossing is exactly at zero and has D²=4.
            // The reverse visit measures from -h, even when the plane test
            // succeeds after swapping the endpoints.
            let h = f32::from_bits(((127 + exponent) as u32) << 23);
            let x = f32::from(x) / 32768.0;
            let z = f32::from(z) / 32768.0;
            let a = [x, 2.0 * h, z];
            let b = [x, -h, z];
            let height = if reverse { h } else { 2.0 * h };
            let distance = height * height;
            let case = Case {
                flags: u16::from(two_sided || reverse) << 1,
                start: if reverse { b } else { a },
                end: if reverse { a } else { b },
                limit: f32::from_bits(distance.to_bits().checked_add_signed(neighbor).unwrap()),
                ..FORWARD_HIT
            };
            input_packet(&case)
        },
    );
}

#[derive(Clone, Debug)]
enum FloatLocation {
    Start(usize),
    End(usize),
    Limit,
}

#[derive(Debug)]
enum Special {
    Float { location: FloatLocation, bits: u32 },
    Packed { component: usize, value: i16 },
}

fn special() -> impl Strategy<Value = Special> {
    let float_bits = prop_oneof![
        4 => prop::sample::select(vec![
            0x0000_0000, 0x8000_0000, 0x0000_0001, 0x8000_0001, 0x007f_ffff, 0x807f_ffff,
            0x0080_0000, 0x8080_0000, 0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0xffc1_2345,
        ]),
        2 => (any::<bool>(), 1_u32..=0x007f_ffff).prop_map(|(sign, payload)|
            (u32::from(sign) << 31) | payload),
        2 => (any::<bool>(), 0_u32..=0x003f_ffff).prop_map(|(sign, payload)|
            (u32::from(sign) << 31) | 0x7fc0_0000 | payload),
    ];
    let location = prop_oneof![
        (0_usize..3).prop_map(FloatLocation::Start),
        (0_usize..3).prop_map(FloatLocation::End),
        Just(FloatLocation::Limit),
    ];
    let packed = prop_oneof![
        2 => prop::sample::select(vec![i16::MIN, i16::MAX, -1, 0, 1]),
        1 => any::<i16>(),
    ];
    prop_oneof![
        3 => (location, float_bits).prop_map(|(location, bits)| Special::Float { location, bits }),
        2 => (0_usize..3, packed).prop_map(|(component, value)| Special::Packed { component, value }),
    ]
}

#[test]
#[ignore = "requires GOG AniMesh.dll and the x86 oracle"]
fn generated_special_values_match_original() {
    compare(1024, (special(), any::<bool>()), |(special, two_sided)| {
        let mut case = Case {
            flags: u16::from(two_sided) << 1,
            ..FORWARD_HIT
        };
        match special {
            Special::Float { location, bits } => {
                let value = f32::from_bits(bits);
                match location {
                    FloatLocation::Start(axis) => case.start[axis] = value,
                    FloatLocation::End(axis) => case.end[axis] = value,
                    FloatLocation::Limit => case.limit = value,
                }
            }
            Special::Packed { component, value } => case.packed[component] = value,
        }
        input_packet(&case)
    });
}
