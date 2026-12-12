use crate::Real;

/// Control.dll RVA 0x34d21 (__frnd). Returns ST(0), CW and SW before the caller pops ST(0).
pub fn frnd(start: u16, value: f64) -> (Real, u16, u16) {
    // A pending unmasked exception could trap before FXRSTOR.
    assert_eq!(
        start & 0x3f,
        0x3f,
        "Control.dll RVA 0x34d21: unmasked x87 exception"
    );
    let mut result = [0; 10];
    let mut scratch = 0_u64;
    let mut control = start;
    let mut status = 0_u16;
    x87!(
        "fldcw word ptr [{control}]",
        "fld qword ptr [{value}]",
        "frndint",
        "fstp qword ptr [{scratch}]",
        "fld qword ptr [{scratch}]",
        "fnstcw word ptr [{control}]",
        "fnstsw word ptr [{status}]",
        "fstp tbyte ptr [{result}]";
        control = in(reg) &raw mut control, value = in(reg) &raw const value,
        scratch = in(reg) &raw mut scratch, status = in(reg) &raw mut status,
        result = in(reg) &raw mut result);
    (result, control, status)
}

/// Control.dll RVA 0x34e94. Returns EAX, CW and SW, replacing the stack copy of the mask.
pub fn set_control_word(
    start: u16,
    seed_ecx: u32,
    desired: u32,
    mask: &mut u32,
) -> (u32, u16, u16) {
    // PUSH ECX reserves the local. FNSTCW overwrites only its low half.
    let mut local = seed_ecx;
    x87!("fldcw word ptr [{start}]", "fstcw word ptr [{local}]";
        start = in(reg) &raw const start, local = in(reg) &raw mut local);
    *mask = (*mask & desired) | (!*mask & local);
    let mut control = 0_u16;
    let mut status = 0_u16;
    x87!("fldcw word ptr [{mask}]", "fnstcw word ptr [{control}]", "fnstsw word ptr [{status}]";
        mask = in(reg) &*mask, control = in(reg) &raw mut control, status = in(reg) &raw mut status);
    (local as i16 as u32, control, status)
}
