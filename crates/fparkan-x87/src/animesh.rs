pub mod bounds;
pub mod matrix_inverse;
pub mod pose;

/// AniMesh.dll RVA 0x19324. Import jump through RVA 0x200e4.
pub fn point_in_poly(
    normal: &[f32; 3],
    vertices: &[&[f32; 3]],
    count: i32,
    point: &[f32; 3],
) -> u32 {
    crate::ngi32::mrn_point_in_poly(normal, vertices, count, point)
}

/// AniMesh.dll RVA 0x11eb0. The result is stored at RVA 0x269c0.
pub fn normal_scale() -> f32 {
    let mut scale = 0.0_f32;
    x87!(
        "fld dword ptr [{one}]",
        "fdiv dword ptr [{divisor}]",
        "fstp dword ptr [{scale}]";
        one = in(reg) &1.0_f32, divisor = in(reg) &32767.0_f32,
        scale = in(reg) &raw mut scale
    );
    scale
}

/// AniMesh.dll RVA 0xee40. Three DWORD copies, including signaling NaNs.
pub fn vector(x: f32, y: f32, z: f32) -> [f32; 3] {
    [x, y, z]
}

/// AniMesh.dll RVA 0xe3b0. Products are pushed Z first and popped X first.
pub fn scale_vector(v: &[f32; 3], factor: f32) -> [f32; 3] {
    let mut out = [0.0_f32; 3];
    x87!(
        "fld dword ptr [{factor}]",
        "fmul dword ptr [{v} + 8]",
        "fld dword ptr [{factor}]",
        "fmul dword ptr [{v} + 4]",
        "fld dword ptr [{factor}]",
        "fmul dword ptr [{v}]",
        "fstp dword ptr [{out}]",
        "fstp dword ptr [{out} + 4]",
        "fstp dword ptr [{out} + 8]";
        factor = in(reg) &raw const factor, v = in(reg) v.as_ptr(),
        out = in(reg) out.as_mut_ptr()
    );
    out
}

/// AniMesh.dll RVA 0xf260. Z passes through ST(0) while X and Y are copied.
pub fn plane(normal: &[f32; 3], anchor: &[f32; 3]) -> [f32; 4] {
    let mut out = [normal[0], normal[1], 0.0, 0.0];
    x87!(
        "fld dword ptr [{normal} + 8]",
        "fst dword ptr [{out} + 8]",
        "fmul dword ptr [{anchor} + 8]",
        "fld dword ptr [{anchor} + 4]",
        "fmul dword ptr [{out} + 4]",
        "faddp st(1), st(0)",
        "fld dword ptr [{out}]",
        "fmul dword ptr [{anchor}]",
        "faddp st(1), st(0)",
        "fchs",
        "fstp dword ptr [{out} + 12]";
        normal = in(reg) normal.as_ptr(), anchor = in(reg) anchor.as_ptr(),
        out = in(reg) out.as_mut_ptr()
    );
    out
}

/// Fields read or written by the triangle visitor, with offsets in AniMesh.dll.
#[derive(Default)]
pub struct TriangleQuery {
    pub vertex_base: u32,      // +0x14
    pub current: [u32; 4],     // +0x1c
    pub vertex_ptrs: [u32; 3], // +0x2c
    pub plane: [f32; 4],       // +0x38
    pub start: [f32; 3],       // +0xa0
    pub end: [f32; 3],         // +0xac
    pub hit: [u32; 5],         // +0xb8
    pub position: [f32; 3],    // +0xcc
    pub distance_squared: f32, // +0xd8
}

/// AniMesh.dll RVA 0x11090. Tests a segment against one indexed triangle.
pub fn visit_triangle(
    q: &mut TriangleQuery,
    flags: u16,
    packed: [i16; 3],
    scale: f32,
    vertices: &[[f32; 3]],
    indices: [u16; 3],
) -> u8 {
    use crate::ngi32::segment_plane;

    let z = f32::from(packed[2]);
    let y = f32::from(packed[1]);
    let x = f32::from(packed[0]);
    let normal = scale_vector(&vector(x, y, z), scale);
    q.plane = plane(&normal, &vertices[usize::from(indices[0])]);

    let mut point = [0.0_f32; 3];
    if flags & 2 != 0 {
        if segment_plane(&q.plane, &q.start, &q.end, &mut point, 0.0) == 0
            && segment_plane(&q.plane, &q.end, &q.start, &mut point, 0.0) == 0
        {
            return 0;
        }
    } else if segment_plane(&q.plane, &q.start, &q.end, &mut point, 0.0) == 0 {
        return 0;
    }

    q.vertex_ptrs = indices.map(|index| q.vertex_base.wrapping_add(12 * u32::from(index)));
    let triangle = indices.map(|index| &vertices[usize::from(index)]);
    if point_in_poly(&normal, &triangle, 3, &point) == 0 {
        return 0;
    }

    let mut distance = 0.0_f32;
    let status: u16;
    // Compare the Z, Y, X sum before the f32 store rounds its exponent.
    x87!(
        "fld dword ptr [{start}]",
        "fsub dword ptr [{point}]",
        "fld dword ptr [{start} + 4]",
        "fsub dword ptr [{point} + 4]",
        "fld dword ptr [{start} + 8]",
        "fsub dword ptr [{point} + 8]",
        "fld st(0)",
        "fmul st(0), st(1)",
        "fld st(2)",
        "fmul st(0), st(3)",
        "faddp st(1), st(0)",
        "fld st(3)",
        "fmul st(0), st(4)",
        "faddp st(1), st(0)",
        "fstp st(3)",
        "fstp st(0)",
        "fstp st(0)",
        "fcom dword ptr [{limit}]",
        "fnstsw ax",
        "test ah, 0x41",
        "jz 2f",
        "fstp dword ptr [{distance}]",
        "jmp 3f",
        "2:",
        "fstp st(0)",
        "3:";
        start = in(reg) q.start.as_ptr(), point = in(reg) point.as_ptr(),
        limit = in(reg) &raw const q.distance_squared, distance = in(reg) &raw mut distance,
        out("ax") status
    );
    if status & 0x4100 == 0 {
        return 0;
    }

    let [first, second, third, fourth] = q.current;
    q.hit = [0, first, second, third, fourth];
    q.distance_squared = distance;
    q.position = point;
    1
}
