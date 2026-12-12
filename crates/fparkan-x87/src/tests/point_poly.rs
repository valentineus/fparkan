use crate::{animesh::point_in_poly, ngi32::mrn_point_in_poly, oracle::compare_abi};

type Point = [f32; 3];
type ContainsPoint = fn(&Point, &[&Point], i32, &Point) -> u32;

struct Input {
    normal: Point,
    point: Point,
    count: i32,
    vertices: Vec<Point>,
}

const SQUARE: [[f32; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
const QUIET_NAN: f32 = f32::from_bits(0x7fc1_2345);

fn embed(axis: usize, [u, v]: [f32; 2]) -> Point {
    match axis {
        0 => [0.0, u, v],
        1 => [v, 0.0, u],
        _ => [u, v, 0.0],
    }
}

fn axis_normal(axis: usize) -> Point {
    let mut normal = [0.0; 3];
    normal[axis] = 1.0;
    normal
}

// GOG Ngi32.dll RVA 0x1e60 and AniMesh.dll RVA 0x19324.
// SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
// SHA-256 65659bf67f20e5be77d67a5b2f59968f61b94293143807fa59ca451c560c4f7e.
fn captured() -> Vec<(Input, u32)> {
    let mut cases = Vec::new();
    for axis in [1, 2, 0] {
        for (point, count, reversed, expected) in [
            ([0.0, 0.0], 4, false, 1),
            ([-1.0, 0.0], 4, false, 1),
            ([1.0, 1.0], 4, false, 1),
            ([-2.0, 0.0], 4, false, 0),
            ([0.0, -2.0], 4, false, 0),
            ([2.0, 0.0], 4, false, 0),
            ([0.0, 2.0], 4, false, 0),
            ([0.0, 0.0], 4, true, 1),
            ([0.0, 0.0], 0, false, 1),
            ([0.0, 0.0], -1, false, 1),
            ([0.0, 0.0], 1, false, 1),
            ([0.0, 1.0], 2, false, 0),
            ([QUIET_NAN, 2.0], 4, false, 1),
        ] {
            let mut normal = axis_normal(axis);
            let mut vertices = SQUARE.map(|v| embed(axis, v));
            if reversed {
                normal = normal.map(|v| -v);
                vertices.reverse();
            }
            cases.push((
                Input {
                    normal,
                    point: embed(axis, point),
                    count,
                    vertices: vertices[..count.max(0) as usize].to_vec(),
                },
                expected,
            ));
        }
    }
    for (normal, expected) in [
        ([1.0, 1.0, 1.0], 1),
        ([1.0, 1.0, 2.0], 0),
        ([1.0, -2.0, 2.0], 1),
        ([-2.0, 1.0, -1.0], 1),
        ([0.0, 0.0, 0.0], 1),
        ([QUIET_NAN, 1.0, 1.0], 1),
        ([1.0, QUIET_NAN, 1.0], 1),
        ([0.0, 1.0, QUIET_NAN], 1),
    ] {
        cases.push((
            Input {
                normal,
                point: [2.0, 0.0, 0.0],
                count: 4,
                vertices: SQUARE.map(|v| embed(2, v)).to_vec(),
            },
            expected,
        ));
    }
    // The edge products at these scales underflow or overflow in binary32.
    for scale in [2.0_f32.powi(-100), 2.0_f32.powi(100)] {
        cases.push((
            Input {
                normal: axis_normal(2),
                point: [2.0 * scale, 0.0, 0.0],
                count: 4,
                vertices: SQUARE.map(|[u, v]| [u * scale, v * scale, 0.0]).to_vec(),
            },
            0,
        ));
    }
    cases
}

#[test]
fn matches_captured_results() {
    for (index, (input, expected)) in captured().into_iter().enumerate() {
        let vertices: Vec<_> = input.vertices.iter().collect();
        for contains_point in [mrn_point_in_poly as ContainsPoint, point_in_poly] {
            assert_eq!(
                contains_point(&input.normal, &vertices, input.count, &input.point),
                expected,
                "vector {}",
                index + 1,
            );
        }
    }
}

fn extra_inputs() -> Vec<Input> {
    let mut inputs = Vec::new();
    let signaling_nan = f32::from_bits(0x7f81_2345);
    let above_one = f32::from_bits(1.0_f32.to_bits() + 1);
    let inf = f32::INFINITY;
    for axis in 0..3 {
        let vertices = SQUARE.map(|v| embed(axis, v));
        for normal in [
            [-1.0, 1.0, 1.0],
            [1.0, -above_one, 1.0],
            [1.0, 1.0, above_one],
            [1.0, -1.0, 0.0],
            [0.0, -1.0, 1.0],
            [-1.0, 0.0, 1.0],
            [0.0, -0.0, -0.0],
            [-inf, inf, inf],
            [0.0, inf, -inf],
            [QUIET_NAN, 1.0, inf],
            [1.0, -QUIET_NAN, -above_one],
            [1.0, 0.0, signaling_nan],
            [-signaling_nan, 1.0, 2.0],
            [1.0, signaling_nan, 2.0],
        ] {
            inputs.push(Input {
                normal,
                point: embed(axis, [2.0, 0.0]),
                count: 4,
                vertices: vertices.to_vec(),
            });
        }

        // The first two edges are unordered, but a later edge can still reject.
        let mut unordered = vertices;
        unordered[0] = embed(axis, [signaling_nan, -1.0]);
        for u in [0.5, above_one] {
            inputs.push(Input {
                normal: axis_normal(axis),
                point: embed(axis, [u, 0.0]),
                count: 4,
                vertices: unordered.to_vec(),
            });
        }
        inputs.push(Input {
            normal: axis_normal(axis),
            point: [0.0; 3],
            count: i32::MIN,
            vertices: Vec::new(),
        });
    }

    let mut state = 0x1af8_b622_u32;
    for i in 0..256 {
        let mut sample = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            if i < 128 {
                (state as i32 >> 16) as f32 / 256.0
            } else {
                f32::from_bits(state)
            }
        };
        let mut point = || std::array::from_fn(|_| sample());
        let count = 1 + i % 9;
        inputs.push(Input {
            normal: point(),
            point: point(),
            count,
            vertices: (0..count).map(|_| point()).collect(),
        });
    }
    inputs
}

fn packet(input: Input) -> Vec<u8> {
    let vertex_count = input.count.max(0) as usize;
    let length = 28 + 16 * vertex_count;
    input
        .normal
        .into_iter()
        .chain(input.point)
        .map(f32::to_bits)
        .chain([input.count as u32])
        .chain((1..=vertex_count).map(|i| (length - 12 * i) as u32))
        .chain(input.vertices.into_iter().rev().flatten().map(f32::to_bits))
        .flat_map(u32::to_le_bytes)
        .collect()
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn matches_original_export_and_import_thunk() {
    let inputs: Vec<_> = captured()
        .into_iter()
        .map(|(input, _)| input)
        .chain(extra_inputs())
        .map(packet)
        .collect();
    for (module, entry, memory, contains_point) in [
        ("Ngi32.dll", 0x1e60, 0, mrn_point_in_poly as ContainsPoint),
        ("AniMesh.dll", 0x19324, 0x200e4, point_in_poly),
    ] {
        compare_abi(module, entry, memory, "pointpoly", &inputs, |bytes| {
            let word = |offset| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
            let read_point =
                |offset| [offset, offset + 4, offset + 8].map(|i| f32::from_bits(word(i)));
            let count = word(24) as i32;
            let vertices: Vec<_> = (0..count.max(0) as usize)
                .map(|i| read_point(word(28 + 4 * i) as usize))
                .collect();
            let pointers: Vec<_> = vertices.iter().collect();
            contains_point(&read_point(0), &pointers, count, &read_point(12))
        });
    }
}
