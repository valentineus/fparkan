use crate::{arealmap::in_tactical_polygon, oracle::compare_abi};

const TEN_ARGUMENTS: [u32; 4] = [0, 0x7fc1_2345, u32::MAX, 0x8000_0000];

#[test]
fn constant_ten_captured_registers() {
    for argument in TEN_ARGUMENTS {
        let ten = [0, 0, 0, 0, 0, 0, 0, 0xa0, 0x02, 0x40];
        assert_eq!(crate::arealmap::constant_ten(argument), (ten, 0x3800));
    }
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 oracle"]
fn constant_ten_matches_original() {
    let packets: Vec<_> = TEN_ARGUMENTS
        .into_iter()
        .map(|arg| {
            let mut packet = vec![0xa5; 16];
            packet[..4].copy_from_slice(&arg.to_le_bytes());
            packet
        })
        .collect();
    compare_abi("ArealMap.dll", 0x1ba60, 0, "bunary", &packets, |bytes| {
        let arg = u32::from_le_bytes(bytes[..4].try_into().unwrap());
        let (real, status) = crate::arealmap::constant_ten(arg);
        bytes[4..14].copy_from_slice(&real);
        bytes[14..].copy_from_slice(&status.to_le_bytes());
        0
    });
}

struct Case {
    count: u32,
    point: [f32; 2],
    vertices: Vec<[f32; 3]>,
    expected: (u32, u16),
}

// GOG ArealMap.dll RVA 0x17b90, output (EAX, x87 SW).
// SHA-256 a25f9254ebb339d70e2e07c8121950191e9584ca0858d8e9c2e2b6c671edf6ea
fn captured_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    let mut push = |shape: &[[f32; 2]], point, expected| {
        cases.push(Case {
            count: shape.len() as u32,
            point,
            vertices: shape
                .iter()
                .enumerate()
                .map(|(index, &[x, y])| [x, y, index as f32])
                .collect(),
            expected,
        });
    };
    push(&[], [0.0, 0.0], (0, 0x0000));
    push(&[[1.0, 1.0]], [1.0, 1.0], (0, 0x4000));

    let square = [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]];
    for (point, expected) in [
        ([2.0, 2.0], (1, 0x0100)),
        ([0.0, 2.0], (0, 0x4000)),
        ([4.0, 2.0], (1, 0x0100)),
        ([2.0, 0.0], (0, 0x0100)),
        ([2.0, 4.0], (1, 0x0100)),
        ([4.0, 4.0], (1, 0x0100)),
        ([0.0, 0.0], (0, 0x4000)),
        ([5.0, 5.0], (0, 0x0100)),
        ([-1.0, 2.0], (0, 0x0000)),
        ([5.0, 2.0], (0, 0x0100)),
    ] {
        push(&square, point, expected);
    }

    // Both windings, scaled by 1, 2^70 and 2^-80.
    for scale in [
        1.0,
        f32::from_bits(0x6280_0000),
        f32::from_bits(0x1780_0000),
    ] {
        let triangle = [[0.0, 0.0], [scale, scale], [0.0, scale]];
        let reversed = [triangle[2], triangle[1], triangle[0]];
        for (x, forward, reverse) in [
            (0.25, (1, 0x0100), (1, 0x0000)),
            (0.5, (1, 0x0100), (1, 0x4000)),
            (0.75, (0, 0x0100), (0, 0x0100)),
        ] {
            let point = [x * scale, 0.5 * scale];
            push(&triangle, point, forward);
            push(&reversed, point, reverse);
        }
    }

    push(&[[0.0, 0.0], [4.0, 4.0]], [1.0, 1.0], (0, 0x4000));
    push(
        &[[0.0, 0.0], square[1], square[1], square[2], square[3]],
        [2.0, 2.0],
        (1, 0x0100),
    );
    push(
        &[square[0], square[2], square[3], square[1]],
        [1.0, 2.0],
        (0, 0x0000),
    );

    let subnormal = f32::from_bits(1);
    let twice_subnormal = f32::from_bits(2);
    push(
        &[
            [0.0, 0.0],
            [twice_subnormal, twice_subnormal],
            [0.0, twice_subnormal],
        ],
        [subnormal, subnormal],
        (1, 0x0102),
    );
    let large = f32::from_bits(0x7f00_0000);
    push(
        &[[-large, -large], [large, large], [-large, large]],
        [0.0, 0.0],
        (1, 0x0100),
    );

    let quiet_nan = f32::from_bits(0x7fc0_0000);
    push(
        &[[0.0, 0.0], [2.0, quiet_nan], [0.0, 2.0]],
        [1.0, 1.0],
        (0, 0x4501),
    );
    push(&square, [quiet_nan, 1.0], (0, 0x4501));
    push(
        &[[0.0, 0.0], [f32::INFINITY, 2.0], [0.0, 2.0]],
        [1.0, 1.0],
        (0, 0x0101),
    );

    let triangle = [[0.0, 0.0], [5.0, 3.0], [0.0, 3.0]];
    // The two adjacent binary32 values straddle the intersection at 5/3.
    for x in [
        1.5,
        f32::from_bits(0x3fd5_5556),
        f32::from_bits(0x3fd5_5555),
    ] {
        push(&triangle, [x, 1.0], (1, 0x0120));
    }

    let signaling_nan = f32::from_bits(0x7f80_0001);
    push(
        &[[0.0, 0.0], [2.0, signaling_nan], [0.0, 2.0]],
        [1.0, 1.0],
        (0, 0x4501),
    );
    cases.push(Case {
        count: 0x8000_0001,
        point: [1.0, 1.0],
        vertices: vec![[0.0, 0.0, 0.0]],
        expected: (0, 0x0100),
    });
    cases
}

#[test]
fn polygon_matches_captured_results() {
    let cases = captured_cases();
    assert_eq!(cases.len(), 43);
    for (index, case) in cases.iter().enumerate() {
        let [x, y] = case.point;
        assert_eq!(
            in_tactical_polygon(&case.vertices, case.count, x, y),
            case.expected,
            "vector {} (count {:#010x}, point {:08x?})",
            index + 1,
            case.count,
            case.point.map(f32::to_bits),
        );
    }
}

fn packet(count: u32, [x, y]: [f32; 2], vertices: &[[f32; 3]]) -> Vec<u8> {
    [count, 20, x.to_bits(), y.to_bits(), 0xa5a5_a5a5]
        .into_iter()
        .chain(vertices.iter().flatten().map(|v| v.to_bits()))
        .flat_map(u32::to_le_bytes)
        .collect()
}

fn compare_polygon(inputs: &[Vec<u8>]) {
    compare_abi("ArealMap.dll", 0x17b90, 0, "polygon", inputs, |packet| {
        let word = |offset| u32::from_le_bytes(packet[offset..offset + 4].try_into().unwrap());
        let count = word(0);
        let vertex_offset = word(4) as usize;
        let x = f32::from_bits(word(8));
        let y = f32::from_bits(word(12));
        let vertices: Vec<_> = (vertex_offset..packet.len())
            .step_by(12)
            .map(|offset| [offset, offset + 4, offset + 8].map(|i| f32::from_bits(word(i))))
            .collect();
        let (eax, sw) = in_tactical_polygon(&vertices, count, x, y);
        packet[16..18].copy_from_slice(&sw.to_le_bytes());
        eax
    });
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn polygon_matches_original_on_captured_vectors() {
    let inputs: Vec<_> = captured_cases()
        .iter()
        .map(|case| packet(case.count, case.point, &case.vertices))
        .collect();
    compare_polygon(&inputs);
}

#[test]
#[ignore = "requires GOG missions, ArealMap.dll and the x86 oracle"]
fn polygon_matches_original_on_mission_paths() {
    use fparkan_mission_format::{decode_tma, TmaProfile};
    use std::path::PathBuf;

    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut directories = vec![root.join("MISSIONS")];
    let mut files = Vec::new();
    while let Some(dir) = directories.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                directories.push(entry.path());
            } else if kind.is_file() && entry.file_name().eq_ignore_ascii_case("data.tma") {
                files.push(entry.path());
            }
        }
    }
    files.sort();
    let mut inputs = Vec::new();
    let mut paths = 0;
    for file in &files {
        let data = std::fs::read(file).unwrap();
        let mission = decode_tma(data.into(), TmaProfile::Strict).unwrap();
        for path in &mission.paths {
            paths += 1;
            let vertices = &path.points;
            let objects = mission.objects.iter().map(|o| &o.position);
            for &[x, y, _] in vertices.iter().chain(objects) {
                inputs.push(packet(vertices.len() as u32, [x, y], vertices));
            }
        }
    }
    assert_eq!((files.len(), paths, inputs.len()), (29, 34, 959));
    compare_polygon(&inputs);
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn polygon_matches_original_on_random_float_bits() {
    let mut state = 0x9e37_79b9_u32;
    let mut float = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        // Include signed infinities alongside the raw finite and NaN bit patterns.
        let bits = if state & 0xff == 0 {
            (state & 0x8000_0000) | 0x7f80_0000
        } else {
            state
        };
        f32::from_bits(bits)
    };
    let inputs: Vec<_> = (0..2048)
        .map(|index| {
            let count = index % 17;
            let point = [float(), float()];
            let vertices: Vec<_> = (0..count).map(|_| [float(), float(), float()]).collect();
            packet(count, point, &vertices)
        })
        .collect();
    compare_polygon(&inputs);
}

struct VerticesCase {
    count: u32,
    points: Vec<[f32; 3]>,
    polygon: Vec<[f32; 3]>,
    expected: (u32, u16),
}

// GOG ArealMap.dll RVA 0x18090, output (EAX, x87 SW).
// SHA-256 a25f9254ebb339d70e2e07c8121950191e9584ca0858d8e9c2e2b6c671edf6ea
fn captured_vertices_cases() -> Vec<VerticesCase> {
    const SUBNORMAL: f32 = f32::from_bits(1);
    const QUIET_NAN: f32 = f32::from_bits(0x7fc0_0000);
    let empty: &[[f32; 2]] = &[];
    let inside: &[[f32; 2]] = &[[1.0, 1.0]];
    let inside_and_corner: &[[f32; 2]] = &[[1.0, 1.0], [4.0, 4.0]];
    let square: &[[f32; 2]] = &[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]];
    let triangle: &[[f32; 2]] = &[[0.0, 0.0], [5.0, 3.0], [0.0, 3.0]];
    let concave: &[[f32; 2]] = &[
        [0.0, 0.0],
        [4.0, 0.0],
        [4.0, 1.0],
        [1.0, 1.0],
        [1.0, 3.0],
        [4.0, 3.0],
        [4.0, 4.0],
        [0.0, 4.0],
    ];

    let xyz = |shape: &[[f32; 2]]| {
        shape
            .iter()
            .enumerate()
            .map(|(index, &[x, y])| [x, y, index as f32])
            .collect()
    };
    [
        (0, empty, empty, (1, 0x0000)),
        (0, empty, square, (1, 0x0000)),
        (1, &[[1.0, 2.0]], empty, (0, 0x0000)),
        (1, inside, square, (1, 0x0100)),
        (1, &[[0.0, 2.0]], square, (0, 0x4000)),
        (
            4,
            &[[1.0, 1.0], [4.0, 2.0], [2.0, 4.0], [3.0, 3.0]],
            square,
            (1, 0x0100),
        ),
        (
            4,
            &[[1.0, 1.0], [1.0, 2.0], [4.0, 0.0], [2.0, 3.0]],
            square,
            (0, 0x0100),
        ),
        (2, &[[5.0, 1.0], [1.0, 1.0]], square, (0, 0x0100)),
        (
            3,
            &[[1.0, 1.0], [0.0, 1.0], [0.0, 0.0]],
            square,
            (0, 0x4000),
        ),
        (2, inside_and_corner, square, (1, 0x0100)),
        (2, inside_and_corner, triangle, (0, 0x0120)),
        (
            3,
            &[[1.0, 1.0], [1.0, 1.0], [1.0, 3.0]],
            triangle,
            (1, 0x0120),
        ),
        (1, &[[QUIET_NAN, 1.0]], square, (0, 0x4501)),
        (2, &[[SUBNORMAL, 2.0], [0.0, 2.0]], square, (0, 0x4002)),
        (0x8000_0001, inside, square, (1, 0x0000)),
        (2, &[[1.5, 1.0], [0.0, 3.0]], triangle, (0, 0x4020)),
        (2, &[[2.0, 2.0], [4.0, 2.0]], concave, (0, 0x0100)),
        (
            3,
            &[[0.5, 2.0], [3.5, 0.5], [3.5, 3.5]],
            concave,
            (1, 0x0100),
        ),
    ]
    .into_iter()
    .map(|(count, points, polygon, expected)| VerticesCase {
        count,
        points: xyz(points),
        polygon: xyz(polygon),
        expected,
    })
    .collect()
}

#[test]
fn all_vertices_inside_matches_captured_results() {
    let cases = captured_vertices_cases();
    assert_eq!(cases.len(), 18);
    for (index, case) in cases.iter().enumerate() {
        assert_eq!(
            crate::arealmap::all_vertices_inside(
                &case.points,
                case.count,
                &case.polygon,
                case.polygon.len() as u32,
            ),
            case.expected,
            "vector {}",
            index + 1,
        );
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn all_vertices_inside_matches_original_on_captured_vectors() {
    let inputs: Vec<_> = captured_vertices_cases()
        .iter()
        .map(|case| {
            [
                case.count,
                20,
                case.polygon.len() as u32,
                20 + case.points.len() as u32 * 12,
                0xa5a5_a5a5,
            ]
            .into_iter()
            .chain(
                case.points
                    .iter()
                    .chain(&case.polygon)
                    .flatten()
                    .map(|coordinate| coordinate.to_bits()),
            )
            .flat_map(u32::to_le_bytes)
            .collect()
        })
        .collect();
    compare_abi("ArealMap.dll", 0x18090, 0, "vertices", &inputs, |packet| {
        let word = |offset| u32::from_le_bytes(packet[offset..offset + 4].try_into().unwrap());
        let points_offset = word(4) as usize;
        let polygon_offset = word(12) as usize;
        let vertices = |range: std::ops::Range<usize>| -> Vec<_> {
            range
                .step_by(12)
                .map(|offset| [offset, offset + 4, offset + 8].map(|i| f32::from_bits(word(i))))
                .collect()
        };
        let (eax, sw) = crate::arealmap::all_vertices_inside(
            &vertices(points_offset..polygon_offset),
            word(0),
            &vertices(polygon_offset..packet.len()),
            word(8),
        );
        packet[16..18].copy_from_slice(&sw.to_le_bytes());
        eax
    });
}
