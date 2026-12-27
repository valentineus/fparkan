use crate::{fistp64, Real, X87Stack};

pub mod area_record;
pub mod arrays;
pub mod hallway;
pub mod hallway_factory;
pub mod hallway_prepare;
pub mod normal;
pub mod player;
pub mod scene;
pub mod system_factory;
pub mod system_grid;
pub mod system_height;
pub mod system_labels;
pub mod system_log;
pub mod system_objects;
pub mod system_owner;
pub mod system_position;
pub mod system_rebuild;
pub mod system_resource;
pub mod system_row;
pub mod system_update;
pub mod tree;

#[cfg(test)]
mod tree_tests;

/// ArealMap.dll RVA 0x1ba60. FLD DWORD PTR [0x1003971c], RET 4.
pub fn constant_ten(_argument: u32) -> (Real, u16) {
    let ten = 10.0_f32;
    let mut result = [0; 10];
    let status: u16;
    x87!(
        "fld dword ptr [{ten}]",
        "fnstsw ax",
        "fstp tbyte ptr [{result}]";
        ten = in(reg) &raw const ten, result = in(reg) &raw mut result, out("ax") status
    );
    (result, status)
}

/// ArealMap.dll RVA 0x30b80. ST(0) and status before the caller pops the result.
pub use crate::crt::exp2stack;

/// ArealMap.dll RVA 0x30e90. __allmul, EDX:EAX.
pub fn allmul(left: u64, right: u64) -> u64 {
    let a = left as u32;
    let b = right as u32;
    let ah = (left >> 32) as u32;
    let bh = (right >> 32) as u32;
    if ah | bh == 0 {
        return u64::from(a) * u64::from(b);
    }
    let cross = ah.wrapping_mul(b).wrapping_add(a.wrapping_mul(bh));
    let product = u64::from(a) * u64::from(b);
    let high = ((product >> 32) as u32).wrapping_add(cross);
    (u64::from(high) << 32) | u64::from(product as u32)
}

/// ArealMap.dll RVA 0x35fc0. __allshl, EDX:EAX and the final ECX.
pub fn allshl(value: u64, ecx: u32) -> (u64, u32) {
    let count = ecx as u8;
    if count >= 64 {
        return (0, ecx);
    }
    if count >= 32 {
        let high = value as u32;
        let ecx = ecx & !0xe0;
        return (u64::from(high << (ecx as u8)) << 32, ecx);
    }
    // SHLD EDX,EAX,CL followed by SHL EAX,CL.
    (value << count, ecx)
}

/// ArealMap.dll RVA 0x1000. FISTP stores both halves at RVA 0x3d0c0.
pub fn round_to_word(value: Real, scratch: &mut i64) -> u32 {
    *scratch = fistp64(value);
    *scratch as u32
}

/// ArealMap.dll RVA 0x17b90 (GOG). Returns EAX and the final x87 status word.
/// A zero count returns immediately. For any other count, the low 31 bits
/// must equal the nonzero slice length, and the byte length must fit in u32.
pub fn in_tactical_polygon(vertices: &[[f32; 3]], count: u32, x: f32, y: f32) -> (u32, u16) {
    if count == 0 {
        return (0, 0);
    }

    let n = (count & 0x7fff_ffff) as usize;
    assert!(
        n != 0 && n == vertices.len() && n <= (u32::MAX / 12) as usize,
        "ArealMap.dll RVA 0x17b90: invalid vertex count"
    );
    // In the original's 32-bit address calculation, the high bit of count
    // falls out when multiplying by the 12-byte vertex stride.
    let last = &vertices[n - 1];
    let mut stack = X87Stack::EMPTY;
    in_tactical_polygon_kernel(
        &mut stack,
        vertices.as_ptr().cast(),
        count,
        last[0].to_bits(),
        last[1].to_bits(),
        x.to_bits(),
        y.to_bits(),
    )
}

/// The same polygon test on a borrowed little-endian vertex stream.
/// The caller's x87 state remains live across the call.
pub(crate) fn in_tactical_polygon_bytes(
    stack: &mut X87Stack,
    vertices: &[u8],
    count: u32,
    x: u32,
    y: u32,
) -> u32 {
    if count == 0 {
        return 0;
    }
    let n = (count & 0x7fff_ffff) as usize;
    assert!(
        n != 0 && n <= vertices.len() / 12 && n <= (u32::MAX / 12) as usize,
        "ArealMap.dll RVA 0x17b90: invalid vertex count"
    );
    let last = &vertices[(n - 1) * 12..];
    let last_x = u32::from_le_bytes(last[..4].try_into().unwrap());
    let last_y = u32::from_le_bytes(last[4..8].try_into().unwrap());
    in_tactical_polygon_kernel(stack, vertices.as_ptr(), count, last_x, last_y, x, y).0
}

// Both callers validate their vertex slices before passing the pointer.
fn in_tactical_polygon_kernel(
    stack: &mut X87Stack,
    vertices: *const u8,
    count: u32,
    last_x: u32,
    last_y: u32,
    x: u32,
    y: u32,
) -> (u32, u16) {
    #[repr(C)]
    struct Scratch {
        prev_x: u32,
        prev_y: u32,
        x: u32,
        y: u32,
        count: u32,
        crossings: u32,
        prev_y_side: u8,
        prev_x_side: u8,
        curr_y_side: u8,
        curr_x_side: u8,
        status: u16,
    }

    let mut scratch = Scratch {
        prev_x: last_x,
        prev_y: last_y,
        x,
        y,
        count,
        crossings: 0,
        prev_y_side: 0,
        prev_x_side: 0,
        curr_y_side: 0,
        curr_x_side: 0,
        status: 0,
    };

    // The signed count check skips the loop when the high bit is set.
    // Otherwise the loop reads exactly n vertices from the validated slice.
    x87!(@stack stack;
        "fld dword ptr [{scratch} + {prev_y}]",
        "fcomp dword ptr [{scratch} + {y}]",
        "fnstsw ax",
        "test ax, 0x100",
        "setz byte ptr [{scratch} + {prev_y_side}]",
        "fld dword ptr [{scratch} + {prev_x}]",
        "fcomp dword ptr [{scratch} + {x}]",
        "fnstsw ax",
        "test ax, 0x100",
        "setz byte ptr [{scratch} + {prev_x_side}]",
        "cmp dword ptr [{scratch} + {count}], 0",
        "jle 5f",
        "2:",
        "fld dword ptr [{vertices}]",
        "fld dword ptr [{vertices} + 4]",
        "fcom dword ptr [{scratch} + {y}]",
        "fnstsw ax",
        "test ax, 0x100",
        "setz byte ptr [{scratch} + {curr_y_side}]",
        "fld st(1)",
        "fcomp dword ptr [{scratch} + {x}]",
        "fnstsw ax",
        "test ax, 0x100",
        "setz byte ptr [{scratch} + {curr_x_side}]",
        // ST(0) and ST(1) hold currY and currX until the two stores at 4.
        "mov al, byte ptr [{scratch} + {curr_y_side}]",
        "cmp al, byte ptr [{scratch} + {prev_y_side}]",
        "je 4f",
        "cmp byte ptr [{scratch} + {curr_x_side}], 0",
        "je 6f",
        "cmp byte ptr [{scratch} + {prev_x_side}], 0",
        "jnz 3f",
        "6:",
        "mov al, byte ptr [{scratch} + {curr_x_side}]",
        "cmp al, byte ptr [{scratch} + {prev_x_side}]",
        "je 4f",
        "fld dword ptr [{scratch} + {prev_y}]",
        "fcomp st(1)",
        "fnstsw ax",
        // Equal Y skips the intersection. Unordered Y continues to it.
        "test ah, 0x44",
        "jnp 4f",
        // Keep all three differences, the product and the quotient in ST.
        // x_hit = (prev_x - curr_x) * (y - curr_y) / (prev_y - curr_y) + curr_x.
        "fld dword ptr [{scratch} + {prev_x}]",
        "fsub st(0), st(2)",
        "fld dword ptr [{scratch} + {y}]",
        "fsub st(0), st(2)",
        "fmulp st(1), st(0)",
        "fld dword ptr [{scratch} + {prev_y}]",
        "fsub st(0), st(2)",
        "fdivp st(1), st(0)",
        "fadd st(0), st(2)",
        "fcomp dword ptr [{scratch} + {x}]",
        "fnstsw ax",
        "test ax, 0x100",
        "jnz 4f",
        "3:",
        "inc dword ptr [{scratch} + {crossings}]",
        "4:",
        "fxch st(1)",
        "fstp dword ptr [{scratch} + {prev_x}]",
        "add {vertices}, 12",
        "dec dword ptr [{scratch} + {count}]",
        "fstp dword ptr [{scratch} + {prev_y}]",
        "mov al, byte ptr [{scratch} + {curr_y_side}]",
        "mov byte ptr [{scratch} + {prev_y_side}], al",
        "mov al, byte ptr [{scratch} + {curr_x_side}]",
        "mov byte ptr [{scratch} + {prev_x_side}], al",
        "jne 2b",
        "5:",
        "fnstsw word ptr [{scratch} + {status}]";
        scratch = in(reg) &raw mut scratch,
        vertices = inout(reg) vertices => _,
        out("eax") _,
        prev_x = const core::mem::offset_of!(Scratch, prev_x),
        prev_y = const core::mem::offset_of!(Scratch, prev_y),
        x = const core::mem::offset_of!(Scratch, x),
        y = const core::mem::offset_of!(Scratch, y),
        count = const core::mem::offset_of!(Scratch, count),
        crossings = const core::mem::offset_of!(Scratch, crossings),
        prev_y_side = const core::mem::offset_of!(Scratch, prev_y_side),
        prev_x_side = const core::mem::offset_of!(Scratch, prev_x_side),
        curr_y_side = const core::mem::offset_of!(Scratch, curr_y_side),
        curr_x_side = const core::mem::offset_of!(Scratch, curr_x_side),
        status = const core::mem::offset_of!(Scratch, status)
    );

    (scratch.crossings & 1, scratch.status)
}

/// ArealMap.dll RVA 0x18090. ECX supplies the points, EDX the polygon.
/// Only the vertices are tested, including for a nonconvex polygon.
pub fn all_vertices_inside(
    points: &[[f32; 3]],
    count: u32,
    polygon: &[[f32; 3]],
    polygon_count: u32,
) -> (u32, u16) {
    if (count as i32) <= 0 {
        return (1, 0);
    }
    let points = points
        .get(..count as usize)
        .expect("ArealMap.dll RVA 0x18090: invalid vertex count");
    let mut status = 0;
    for &[x, y, _] in points {
        let (inside, sw) = in_tactical_polygon(polygon, polygon_count, x, y);
        // Each isolated call starts with FNINIT. In the DLL the six x87
        // exception flags stay set across calls, unlike the comparison bits.
        status = (status & 0x003f) | sw;
        if inside == 0 {
            return (0, status);
        }
    }
    (1, status)
}
