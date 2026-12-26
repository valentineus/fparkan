//! x87 operations with the engine's control word (`0x007f`).

#[cfg(not(any(
    target_arch = "x86_64",
    all(target_arch = "x86", target_feature = "sse2")
)))]
compile_error!("fparkan-x87 requires x86_64 or x86 with SSE2");

/// The little-endian memory representation of an 80-bit x87 register.
pub type Real = [u8; 10];

/// Physical register tags and logical ST(0)..ST(7), including empty slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct X87Stack {
    pub status: u16,
    pub tags: u16,
    pub st: [Real; 8],
}

impl X87Stack {
    /// The state FNINIT leaves: no flags, every register empty.
    pub const EMPTY: Self = Self {
        status: 0,
        tags: 0xffff,
        st: [[0; 10]; 8],
    };
}

#[repr(C, align(16))]
struct HostFpuContext {
    saved: core::mem::MaybeUninit<[u8; 512]>,
    control_word: u16,
}

// Instructions supplied by the caller must use valid memory operands and
// leave the CPU stack alone. Execution must reach FXRSTOR.
macro_rules! x87 {
    (@run $save:literal, $restore:literal; $($instruction:literal),+; $($operands:tt)*) => {{
        let mut host = $crate::HostFpuContext {
            saved: core::mem::MaybeUninit::uninit(),
            control_word: 0x007f,
        };
        // SAFETY: `host` begins with a 16-byte-aligned FXSAVE area. FXRSTOR
        // reads the area just written by FXSAVE and restores the host state.
        // The surrounding Rust code supplies the memory used by the chain.
        unsafe {
            core::arch::asm!(
                $save,
                "fninit",
                "fldcw word ptr [{host} + {control_offset}]",
                $($instruction,)+
                $restore,
                $($operands)*,
                host = in(reg) &raw mut host,
                control_offset = const core::mem::offset_of!($crate::HostFpuContext, control_word),
                options(nostack),
            );
        }
    }};
    (@stack $stack:ident $(, $control:ident)?; $($instruction:literal),* $(,)?; $($first:tt $($rest:tt)*)?) => {{
        // Protected-mode FRSTOR/FNSAVE image. Only the register stack, tags
        // and status cross the call boundary. All exceptions stay masked.
        #[repr(C)]
        struct Image {
            control: u32,
            status: u32,
            tags: u32,
            pointers: [u32; 4],
            st: [$crate::Real; 8],
        }
        const _: () = assert!(core::mem::size_of::<Image>() == 108);
        let mut image = Image {
            control: 0x007f,
            status: u32::from($stack.status),
            tags: u32::from($stack.tags),
            pointers: [0; 4],
            st: $stack.st,
        };
        $(
            // A helper may change precision between two x87 sequences.
            // Reject unmasked exceptions before restoring the supplied word.
            assert_eq!(*$control & 0x003f, 0x003f);
            image.control = u32::from(*$control);
        )?
        x87!("frstor [{image}]", $($instruction,)* "fnsave [{image}]";
            image = in(reg) &raw mut image $(, $first $($rest)*)?);
        $(*$control = image.control as u16;)?
        $stack.status = image.status as u16;
        $stack.tags = image.tags as u16;
        $stack.st = image.st;
    }};
    ($($instruction:literal),+ $(,)?; $($operands:tt)*) => {{
        #[cfg(target_arch = "x86_64")]
        x87!(@run "fxsave64 [{host}]", "fxrstor64 [{host}]"; $($instruction),+; $($operands)*);
        #[cfg(all(target_arch = "x86", target_feature = "sse2"))]
        x87!(@run "fxsave [{host}]", "fxrstor [{host}]"; $($instruction),+; $($operands)*);
    }};
}

// MM0 shares physical register 0 with x87. Keep the tag, TOP and register
// changes even if the caller only needs the replicated low word.
fn mmx_splat_word(stack: &mut X87Stack, color: u32) -> u64 {
    let mut result = 0_u64;
    x87!(@stack stack;
        "movd mm0, dword ptr [{color}]",
        "pshufw mm0, mm0, 0",
        "movq qword ptr [{result}], mm0";
        color = in(reg) &raw const color, result = in(reg) &raw mut result
    );
    result
}

fn mmx_empty(stack: &mut X87Stack) {
    x87!(@stack stack; "emms";);
}

// MMX aliases physical x87 registers. Even the paths that only prepare
// masks reset TOP, but they leave the other five registers intact.
fn mmx_write(stack: &mut X87Stack, values: &[u64; 8], all: bool) {
    if all {
        x87!(@stack stack;
            "movq mm0, qword ptr [{p}]", "movq mm1, qword ptr [{p}+8]",
            "movq mm2, qword ptr [{p}+16]", "movq mm3, qword ptr [{p}+24]",
            "movq mm4, qword ptr [{p}+32]", "movq mm5, qword ptr [{p}+40]",
            "movq mm6, qword ptr [{p}+48]", "movq mm7, qword ptr [{p}+56]";
            p = in(reg) values.as_ptr()
        );
    } else {
        x87!(@stack stack;
            "movq mm5, qword ptr [{p}+40]", "movq mm6, qword ptr [{p}+48]",
            "movq mm7, qword ptr [{p}+56]";
            p = in(reg) values.as_ptr()
        );
    }
}

// Save the caller's complete x87/SSE context, including pending exceptions.
// Operand order determines which NaN survives when both inputs are NaNs.
fn compose_row(left: &[u32; 4], right: &[u32; 16], mxcsr: &mut u32) -> [u32; 4] {
    assert!(matches!(*mxcsr & !0x3f, 0x1f80 | 0x9f80));
    let mut out = [0; 4];
    x87!(
        "ldmxcsr dword ptr [{csr}]",
        "movups xmm0, [{l}]", "movaps xmm1, xmm0",
        "movaps xmm2, xmm0", "movaps xmm3, xmm0",
        "shufps xmm0, xmm0, 0", "shufps xmm1, xmm1, 0x55",
        "shufps xmm2, xmm2, 0xaa", "shufps xmm3, xmm3, 0xff",
        "movups xmm4, [{r}]", "mulps xmm0, xmm4",
        "movups xmm4, [{r}+16]", "mulps xmm1, xmm4",
        "addps xmm0, xmm1",
        "movups xmm4, [{r}+32]", "mulps xmm2, xmm4",
        "movups xmm4, [{r}+48]", "mulps xmm3, xmm4",
        "addps xmm2, xmm0", "addps xmm2, xmm3",
        "movups [{out}], xmm2", "stmxcsr dword ptr [{csr}]";
        l = in(reg) left.as_ptr(), r = in(reg) right.as_ptr(),
        out = in(reg) out.as_mut_ptr(), csr = in(reg) mxcsr
    );
    out
}

// Ngi32.dll RVA 0x76d0. Keep the product in ST(0) until the offset is added.
fn draw_uv(stack: &mut X87Stack, bits: u32, scale: u32, origin: u32) -> u32 {
    let mut result = 0;
    x87!(@stack stack;
        "fld dword ptr [{v}]", "fmul dword ptr [{scale}]",
        "fadd dword ptr [{origin}]", "fstp dword ptr [{out}]";
        v = in(reg) &raw const bits, scale = in(reg) &raw const scale,
        origin = in(reg) &raw const origin, out = in(reg) &raw mut result
    );
    result
}

fn projection_size(stack: &mut X87Stack, value: u32) -> f32 {
    let input = i64::from(value);
    let mut size = 0.0;
    x87!(@stack stack;
        "fild qword ptr [{src}]", "fstp dword ptr [{dst}]";
        src = in(reg) &raw const input, dst = in(reg) &raw mut size
    );
    size
}

fn projection_axis(stack: &mut X87Stack, xyz: [f32; 3], row: &[f32], size: f32) -> f32 {
    assert!(
        row.len() >= 4,
        "Ngi32.dll RVA 0x10820: incomplete matrix row"
    );
    let v = [xyz[0], xyz[1], xyz[2], 0.5, size];
    let mut result = 0.0;
    x87!(@stack stack;
        "fld dword ptr [{v}]", "fmul dword ptr [{m}]",
        "fld dword ptr [{v}+8]", "fmul dword ptr [{m}+8]",
        "faddp st(1), st(0)",
        "fld dword ptr [{v}+4]", "fmul dword ptr [{m}+4]",
        "faddp st(1), st(0)", "fadd dword ptr [{m}+12]",
        "fadd dword ptr [{v}+12]", "fmul dword ptr [{v}+16]",
        "fstp dword ptr [{dst}]";
        v = in(reg) v.as_ptr(), m = in(reg) row.as_ptr(), dst = in(reg) &raw mut result
    );
    result
}

fn projection_front(stack: &mut X87Stack, triangle: &[[f32; 2]; 3]) -> bool {
    x87!(@stack stack;
        "fld dword ptr [{p}+20]", "fsub dword ptr [{p}+4]",
        "fld dword ptr [{p}+8]", "fsub dword ptr [{p}]",
        "fmulp st(1), st(0)",
        "fld dword ptr [{p}+12]", "fsub dword ptr [{p}+4]",
        "fld dword ptr [{p}+16]", "fsub dword ptr [{p}]",
        "fmulp st(1), st(0)", "fcompp";
        p = in(reg) triangle.as_ptr()
    );
    stack.status & 0x4100 != 0
}

// x87 operations for the two scan edges. The left X stays in ST(0)
// across scanlines. The right X is rounded to m32real after every step.
fn scan_push(stack: &mut X87Stack, value: f32) {
    x87!(@stack stack; "fld dword ptr [{v}]"; v = in(reg) &raw const value);
}

fn scan_pop(stack: &mut X87Stack) {
    x87!(@stack stack; "fstp st(0)";);
}

fn scan_greater(stack: &mut X87Stack, y: f32) -> bool {
    x87!(@stack stack; "fcom dword ptr [{y}]"; y = in(reg) &raw const y);
    stack.status & 0x4100 == 0
}

fn scan_round_pop(stack: &mut X87Stack) -> i32 {
    let mut result = 0_i64;
    x87!(@stack stack; "fistp qword ptr [{v}]"; v = in(reg) &raw mut result);
    result as i32
}

fn scan_store_pop(stack: &mut X87Stack) -> f32 {
    let mut result = 0.0_f32;
    x87!(@stack stack; "fstp dword ptr [{v}]"; v = in(reg) &raw mut result);
    result
}

fn scan_edge(stack: &mut X87Stack, from: [f32; 2], to: [f32; 2], y: i32) -> f32 {
    // Ngi32.dll, constants at 0x317d8 and 0x31214.
    let inputs = [
        from[0],
        from[1],
        to[0],
        to[1],
        f32::from_bits(0x0500_0000),
        0.5,
    ];
    let mut slope = 0.0_f32;
    x87!(@stack stack;
        "fld dword ptr [{p}+8]", "fsub dword ptr [{p}]",
        "fld dword ptr [{p}+12]", "fsub dword ptr [{p}+4]",
        "fadd dword ptr [{p}+16]", "fdivp st(1), st(0)",
        "fstp dword ptr [{slope}]", "fild dword ptr [{y}]",
        "fadd dword ptr [{p}+20]", "fsub dword ptr [{p}+4]",
        "fmul dword ptr [{slope}]", "fadd dword ptr [{p}]";
        p = in(reg) inputs.as_ptr(), slope = in(reg) &raw mut slope, y = in(reg) &raw const y
    );
    slope
}

fn scan_step(stack: &mut X87Stack, dxl: f32, dxr: f32, right: &mut f32) -> (i32, i32) {
    let mut bounds = [0_i64; 2];
    let slopes = [dxl, dxr];
    x87!(@stack stack;
        "fld st(0)", "fistp qword ptr [{bounds}]",
        "fld dword ptr [{right}]", "fistp qword ptr [{bounds}+8]",
        "fadd dword ptr [{slopes}]", "fld dword ptr [{right}]",
        "fadd dword ptr [{slopes}+4]", "fstp dword ptr [{right}]";
        bounds = in(reg) bounds.as_mut_ptr(), slopes = in(reg) slopes.as_ptr(),
        right = in(reg) &raw mut *right
    );
    (bounds[0] as i32, bounds[1] as i32)
}

pub fn fld32(src: f32) -> Real {
    let mut dst = [0; 10];
    x87!("fld dword ptr [{src}]", "fstp tbyte ptr [{dst}]";
        src = in(reg) &raw const src, dst = in(reg) &raw mut dst);
    dst
}

pub fn fld64(src: f64) -> Real {
    let mut dst = [0; 10];
    x87!("fld qword ptr [{src}]", "fstp tbyte ptr [{dst}]";
        src = in(reg) &raw const src, dst = in(reg) &raw mut dst);
    dst
}

pub fn fild32(src: i32) -> Real {
    let mut dst = [0; 10];
    x87!("fild dword ptr [{src}]", "fstp tbyte ptr [{dst}]";
        src = in(reg) &raw const src, dst = in(reg) &raw mut dst);
    dst
}

pub fn fild64(src: i64) -> Real {
    let mut dst = [0; 10];
    x87!("fild qword ptr [{src}]", "fstp tbyte ptr [{dst}]";
        src = in(reg) &raw const src, dst = in(reg) &raw mut dst);
    dst
}

pub fn fst32(src: Real) -> f32 {
    let mut dst = 0.0_f32;
    x87!("fld tbyte ptr [{src}]", "fstp dword ptr [{dst}]";
        src = in(reg) &raw const src, dst = in(reg) &raw mut dst);
    dst
}

pub fn fst64(src: Real) -> f64 {
    let mut dst = 0.0_f64;
    x87!("fld tbyte ptr [{src}]", "fstp qword ptr [{dst}]";
        src = in(reg) &raw const src, dst = in(reg) &raw mut dst);
    dst
}

pub fn fistp64(src: Real) -> i64 {
    let mut dst = 0_i64;
    x87!("fld tbyte ptr [{src}]", "fistp qword ptr [{dst}]";
        src = in(reg) &raw const src, dst = in(reg) &raw mut dst);
    dst
}

pub fn fsin(src: Real) -> Real {
    let mut dst = [0; 10];
    x87!("fld tbyte ptr [{src}]", "fsin", "fstp tbyte ptr [{dst}]";
        src = in(reg) &raw const src, dst = in(reg) &raw mut dst);
    dst
}

pub fn fcos(src: Real) -> Real {
    let mut dst = [0; 10];
    x87!("fld tbyte ptr [{src}]", "fcos", "fstp tbyte ptr [{dst}]";
        src = in(reg) &raw const src, dst = in(reg) &raw mut dst);
    dst
}

pub fn fsqrt(src: Real) -> Real {
    let mut dst = [0; 10];
    x87!("fld tbyte ptr [{src}]", "fsqrt", "fstp tbyte ptr [{dst}]";
        src = in(reg) &raw const src, dst = in(reg) &raw mut dst);
    dst
}

pub fn fpatan(y: Real, x: Real) -> Real {
    let mut dst = [0; 10];
    x87!(
        "fld tbyte ptr [{y}]",
        "fld tbyte ptr [{x}]",
        "fpatan",
        "fstp tbyte ptr [{dst}]";
        y = in(reg) &raw const y, x = in(reg) &raw const x, dst = in(reg) &raw mut dst
    );
    dst
}

/// FLD m32real, FADD m32real, FSTP m32real. A separate FLD of the
/// second operand would quiet a signaling NaN before the addition.
pub fn fadd32(value: f32, memory: f32) -> f32 {
    let mut dst = 0.0_f32;
    x87!(
        "fld dword ptr [{value}]",
        "fadd dword ptr [{memory}]",
        "fstp dword ptr [{dst}]";
        value = in(reg) &raw const value,
        memory = in(reg) &raw const memory,
        dst = in(reg) &raw mut dst
    );
    dst
}

pub fn fadd(a: Real, b: Real) -> Real {
    let mut dst = [0; 10];
    x87!(
        "fld tbyte ptr [{a}]",
        "fld tbyte ptr [{b}]",
        "faddp",
        "fstp tbyte ptr [{dst}]";
        a = in(reg) &raw const a, b = in(reg) &raw const b, dst = in(reg) &raw mut dst
    );
    dst
}

pub fn fmul(a: Real, b: Real) -> Real {
    let mut dst = [0; 10];
    x87!(
        "fld tbyte ptr [{a}]",
        "fld tbyte ptr [{b}]",
        "fmulp",
        "fstp tbyte ptr [{dst}]";
        a = in(reg) &raw const a, b = in(reg) &raw const b, dst = in(reg) &raw mut dst
    );
    dst
}

pub fn fdiv(a: Real, b: Real) -> Real {
    let mut dst = [0; 10];
    x87!(
        "fld tbyte ptr [{a}]",
        "fld tbyte ptr [{b}]",
        "fdivp st(1), st(0)",
        "fstp tbyte ptr [{dst}]";
        a = in(reg) &raw const a, b = in(reg) &raw const b, dst = in(reg) &raw mut dst
    );
    dst
}

pub mod ai;
pub mod animesh;
pub mod arealmap;
pub mod behavior;
pub mod control;
pub mod crt;
pub mod effect;
pub mod iron3d;
pub mod misload;
pub mod ngi32;
pub mod services;
pub mod sse;
mod stack;
pub mod terrain;
pub mod vector;
pub mod wizard;
pub mod world3d;

#[cfg(test)]
#[path = "../../../tools/oracle/compare.rs"]
mod oracle;
#[cfg(test)]
#[path = "../../../tools/oracle/property.rs"]
mod property;
#[cfg(test)]
mod tests;
