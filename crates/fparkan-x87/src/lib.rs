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
pub mod effect;
pub mod iron3d;
pub mod ngi32;
pub mod services;
pub mod terrain;
pub mod wizard;
pub mod world3d;

#[cfg(test)]
#[path = "../../../tools/oracle/compare.rs"]
mod oracle;
#[cfg(test)]
mod tests;
