use crate::Real;

pub mod camera;
pub mod camera_motion;
pub mod collision_manager;
pub mod collision_object;
pub mod damage_cancel;
pub mod damage_ingress;
pub mod damage_message;
pub mod damage_multiplier;
pub mod damage_selector;
pub mod detached;
pub mod detachment;
pub mod device_binding;
pub mod division;
pub mod effect_basis;
pub mod manual_phase;
pub mod node_value;
pub mod owner_dispatch;
pub mod owner_init;
pub mod owner_profile_recalc;
pub mod owner_query;
pub mod owner_refresh;
pub mod physical_refresh;
pub mod pose;
pub mod remainder;
pub mod secondary_motion;
pub mod secondary_update;
pub mod shield_absorb;
pub mod support;
pub mod timeline;
mod vector;
pub mod weapon_target;

/// Control.dll RVA 0x344e0. ST(0) and status before the caller pops the result.
pub use crate::crt::exp2stack;

/// Control.dll RVA 0x34d21 (__frnd). Returns ST(0), CW and SW before the caller pops ST(0).
pub fn frnd(start: u16, value: f64) -> (Real, u16, u16) {
    // A pending unmasked exception could trap before FXRSTOR.
    assert_eq!(
        start & 0x3f,
        0x3f,
        "Control.dll RVA 0x34d21: unmasked x87 exception"
    );
    let mut stack = crate::X87Stack::EMPTY;
    let mut control = start;
    crate::crt::floor::frnd(&mut stack, &mut control, value.to_bits());
    (stack.st[0], control, stack.status)
}

/// Control.dll RVA 0x34e94 and Terrain.dll RVA 0x5bbaf.
/// Returns EAX, CW and SW, replacing the stack copy of the mask.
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

/// The address-space and node interface used by the base resource device.
/// Addresses identify the same live objects throughout a callback.
pub trait ResourceDeviceHost {
    type Error;

    fn read_word(&mut self, address: u32) -> Result<u32, Self::Error>;
    fn write_word(&mut self, address: u32, value: u32) -> Result<(), Self::Error>;
    /// The node's +0x0c slot may replace the local and change the x87 stack.
    fn query(
        &mut self,
        node: u32,
        key: u32,
        selector: u32,
        value: &mut u32,
        stack: &mut crate::X87Stack,
    ) -> Result<(), Self::Error>;
}

/// Control.dll RVA 0x21820. The local starts with the receiver's address.
pub fn resource_gate_on_stack<E>(
    stack: &mut crate::X87Stack,
    key: u32,
    receiver: u32,
    query: impl FnOnce(u32, u32, &mut u32, &mut crate::X87Stack) -> Result<(), E>,
) -> Result<u32, E> {
    let mut local = receiver;
    query(key, 1, &mut local, stack)?;
    stack.fld_m32(local);
    let status = stack.fcomp_m32(0);
    Ok(u32::from(status & 0x4000 != 0))
}

/// Control.dll RVA 0x21820 for the base resource device.
pub fn resource_gate_21820<H: ResourceDeviceHost>(
    host: &mut H,
    device: u32,
    stack: &mut crate::X87Stack,
) -> Result<u32, H::Error> {
    let node = host.read_word(device.wrapping_add(0x44))?;
    let key = host.read_word(device.wrapping_add(4))?;
    resource_gate_on_stack(stack, key, device, |key, selector, value, stack| {
        host.query(node, key, selector, value, stack)
    })
}

/// Control.dll RVA 0x21820. The provider can overwrite the local seeded by PUSH ECX.
pub fn resource_gate(
    key: u32,
    receiver: u32,
    query: impl FnOnce(u32, u32, &mut u32),
) -> (u32, u16) {
    let mut stack = crate::X87Stack::EMPTY;
    let eax = resource_gate_on_stack(&mut stack, key, receiver, |key, selector, value, _| {
        query(key, selector, value);
        Ok::<_, core::convert::Infallible>(())
    })
    .unwrap();
    (eax, stack.status)
}

// Control.dll RVA 0x265c0. The original reloads each component after FCOMP.
// C0 also selects FCHS and replacement for unordered comparisons.
fn drive_max(stack: &mut crate::X87Stack, values: [u32; 3]) -> u32 {
    let mut locals = [0_u32; 2]; // +0 zero, +4 binary32 maximum.
    x87!(@stack stack;
        "fld dword ptr [{v}+8]", "fcomp dword ptr [{local}]", "fld dword ptr [{v}+8]",
        "fnstsw ax", "test ah, 1", "jz 2f", "fchs", "2:",
        "fld dword ptr [{v}+4]", "fcomp dword ptr [{local}]", "fld dword ptr [{v}+4]",
        "fnstsw ax", "test ah, 1", "jz 3f", "fchs", "3:",
        "fld dword ptr [{v}]", "fcomp dword ptr [{local}]", "fld dword ptr [{v}]",
        "fnstsw ax", "test ah, 1", "jz 4f", "fchs", "4:",
        "fst dword ptr [{local}+4]", "fcomp st(1)", "fnstsw ax", "test ah, 1",
        "jz 5f", "fstp dword ptr [{local}+4]", "jmp 6f", "5:", "fstp st(0)", "6:",
        "fld dword ptr [{local}+4]", "fcomp st(1)", "fnstsw ax", "test ah, 1",
        "jz 7f", "fstp dword ptr [{local}+4]", "jmp 8f", "7:", "fstp st(0)", "8:";
        v = in(reg) values.as_ptr(), local = in(reg) locals.as_mut_ptr(), out("ax") _
    );
    locals[1]
}

/// Control.dll RVA 0x265c0. The gate and descriptor are read in native order.
/// The result remains in ST(0) until the caller chooses to store it.
pub fn drive_rate<E>(
    state: u32,
    velocity_bits: [u32; 3],
    limit_bits: [u32; 3],
    factor: u32,
    dt: u32,
    gate: impl FnOnce() -> Result<(u32, u16), E>,
    descriptor: impl FnOnce() -> Result<u32, E>,
) -> Result<crate::X87Stack, E> {
    let (blocked, status) = if state == 0 {
        (true, 0)
    } else {
        let (eax, sw) = gate()?;
        (eax == 1, sw)
    };
    let mut stack = crate::X87Stack {
        status,
        ..crate::X87Stack::EMPTY
    };
    if blocked {
        stack.fld_m32(0);
        return Ok(stack);
    }
    let velocity = drive_max(&mut stack, velocity_bits);
    let limit = drive_max(&mut stack, limit_bits);
    let bounds = [velocity, limit];
    x87!(@stack stack;
        "fld dword ptr [{p}]", "fdiv dword ptr [{p}+4]";
        p = in(reg) bounds.as_ptr()
    );
    let operands = [descriptor()?, factor, dt];
    x87!(@stack stack;
        "fmul dword ptr [{p}]", "fmul dword ptr [{p}+4]",
        "fmul dword ptr [{p}+8]", "fchs";
        p = in(reg) operands.as_ptr()
    );
    Ok(stack)
}

// The product stays in ST(0) until its caller stores it.
fn default_rate_product<E>(
    stack: &mut crate::X87Stack,
    interval: u32,
    descriptor: impl FnOnce() -> Result<u32, E>,
) -> Result<(), E> {
    stack.fld_m32(interval);
    stack.fmul_m32(descriptor()?);
    stack.fchs();
    Ok(())
}

/// Control.dll RVA 0x21860 on the base device's shared x87 stack.
/// The descriptor is read after the virtual gate returns.
pub fn default_rate_21860<H: ResourceDeviceHost>(
    host: &mut H,
    device: u32,
    interval: u32,
    stack: &mut crate::X87Stack,
) -> Result<(), H::Error> {
    if host.read_word(device.wrapping_add(0x50))? == 0
        || resource_gate_21820(host, device, stack)? == 1
    {
        stack.fld_m32(0);
    } else {
        let descriptor = host.read_word(device.wrapping_add(0x48))?;
        default_rate_product(stack, interval, || {
            host.read_word(descriptor.wrapping_add(0x20))
        })?;
    }
    Ok(())
}

/// Control.dll RVA 0x21860. Returns ST(0) and the status before the caller pops it.
pub fn default_rate(
    state: u32,
    descriptor: u32,
    interval: u32,
    gate: impl FnOnce() -> u32,
) -> (Real, u16) {
    let mut stack = crate::X87Stack::EMPTY;
    if state == 0 || gate() == 1 {
        stack.fld_m32(0);
    } else {
        default_rate_product(&mut stack, interval, || {
            Ok::<_, core::convert::Infallible>(descriptor)
        })
        .unwrap();
    }
    (stack.st[0], stack.status)
}

/// Control.dll RVA 0x2e540. Returns ST(0) and the status before the caller pops it.
pub fn tag26_rate(
    state: u32,
    descriptor: u32,
    extra: u32,
    interval: u32,
    gate: impl FnOnce() -> u32,
) -> (Real, u16) {
    let mut result = [0; 10];
    let status: u16;
    if state == 0 || gate() == 1 {
        let zero = 0_u32; // RVA 0x3b18c.
        x87!("fld dword ptr [{zero}]", "fnstsw ax", "fstp tbyte ptr [{result}]";
            zero = in(reg) &raw const zero, result = in(reg) &raw mut result, out("ax") status);
    } else {
        let operands = [descriptor, extra, interval];
        x87!(
            "fld dword ptr [{operands}]",
            "fadd dword ptr [{operands} + 4]",
            "fmul dword ptr [{operands} + 8]",
            "fchs",
            "fnstsw ax",
            "fstp tbyte ptr [{result}]";
            operands = in(reg) operands.as_ptr(), result = in(reg) &raw mut result, out("ax") status);
    }
    (result, status)
}

/// Control.dll RVA 0x21890 on the base device. The second stack argument
/// replaces +0x4c only when the virtual gate does not return 1.
pub fn update_multiplier_21890<H: ResourceDeviceHost>(
    host: &mut H,
    device: u32,
    allocation: u32,
    stack: &mut crate::X87Stack,
) -> Result<u32, H::Error> {
    if host.read_word(device.wrapping_add(0x50))? == 0 {
        return Ok(0);
    }
    let eax = resource_gate_21820(host, device, stack)?;
    if eax != 1 {
        host.write_word(device.wrapping_add(0x4c), allocation)?;
    }
    Ok(eax)
}

/// Control.dll RVA 0x21890. Returns EAX and can replace the word at device +0x4c.
pub fn update_multiplier(
    state: u32,
    multiplier: &mut u32,
    _interval: u32,
    allocation: u32,
    gate: impl FnOnce() -> u32,
) -> u32 {
    if state == 0 {
        return 0;
    }
    let eax = gate();
    if eax != 1 {
        *multiplier = allocation;
    }
    eax
}

/// Read a device coefficient with an empty entry stack.
pub fn resource_value(
    key: u32,
    selector: u32,
    coefficients: &[u32],
    multiplier: u32,
    query: impl FnOnce(u32, u32, &mut u32),
) -> (Real, u16) {
    let mut stack = crate::X87Stack::EMPTY;
    resource_value_on_stack(
        &mut stack,
        key,
        selector,
        coefficients,
        multiplier,
        |key, selector, value, _| query(key, selector, value),
    );
    (stack.st[0], stack.status)
}

/// Control.dll RVA 0x21d00. Leave the result in ST(0), including the
/// effects of the local binary32 store and any nested provider call.
pub fn resource_value_on_stack(
    stack: &mut crate::X87Stack,
    key: u32,
    selector: u32,
    coefficients: &[u32],
    multiplier: u32,
    query: impl FnOnce(u32, u32, &mut u32, &mut crate::X87Stack),
) {
    #[repr(C)]
    struct Operands {
        selector: u32,
        coefficient: u32,
        multiplier: u32,
        local: u32,
        argument: u32,
    }

    let mut operands = Operands {
        selector,
        coefficient: *coefficients
            .get((selector & 0xff) as usize)
            .expect("Control.dll RVA 0x21d00: missing resource coefficient"),
        multiplier,
        local: 0,
        argument: selector,
    };
    // Keep the common path in one host FPU save/restore. When a provider
    // is needed it sees the coefficient already popped from the stack.
    x87!(@stack stack;
        "fld dword ptr [{operands} + {coefficient}]",
        "fst dword ptr [{operands} + {local}]",
        "test dword ptr [{operands} + {selector}], 0x100",
        "jnz 3f",
        "test dword ptr [{operands} + {selector}], 0x200",
        "jz 4f",
        "fmul dword ptr [{operands} + {multiplier}]",
        "jmp 4f",
        "3:",
        "fstp st(0)",
        "4:";
        operands = in(reg) &raw mut operands,
        selector = const core::mem::offset_of!(Operands, selector),
        coefficient = const core::mem::offset_of!(Operands, coefficient),
        multiplier = const core::mem::offset_of!(Operands, multiplier),
        local = const core::mem::offset_of!(Operands, local));

    if selector & 0x100 != 0 {
        query(key, 1, &mut operands.argument, stack);
        x87!(@stack stack;
            "fld dword ptr [{operands} + {argument}]",
            "fmul dword ptr [{operands} + {local}]",
            "test dword ptr [{operands} + {selector}], 0x200",
            "jz 2f",
            "fmul dword ptr [{operands} + {multiplier}]",
            "2:";
            operands = in(reg) &raw const operands,
            argument = const core::mem::offset_of!(Operands, argument),
            selector = const core::mem::offset_of!(Operands, selector),
            multiplier = const core::mem::offset_of!(Operands, multiplier),
            local = const core::mem::offset_of!(Operands, local));
    }
}

/// Control.dll RVA 0x3506e. ST(1) is present when returning to the immediate caller.
pub fn exp_fraction(
    value: crate::Real,
    ch: u8,
    dl: &mut u8,
    frame: &mut [u8; 24],
) -> (crate::Real, Option<crate::Real>, u16) {
    let comparison_limit: crate::Real = [0, 0, 0, 0, 0, 0, 0xff, 0xff, 0x0d, 0x40];
    let infinity: crate::Real = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x7f];
    let mut operands = [value, comparison_limit, infinity];
    // DH carries the original CH on entry and the return path on exit.
    let registers = u16::from_le_bytes([*dl, ch]);
    let exit_registers: u16;
    let status: u16;
    x87!(
        "fld tbyte ptr [{operands}]",
        "fld st(0)",
        "fabs",
        "fld tbyte ptr [{operands} + 10]",
        "fcompp",
        "fwait",
        "fnstsw word ptr [{frame}]",
        "fwait",
        "test byte ptr [{frame} + 1], 0x41",
        "jnz 2f",
        "fld st(0)",
        "frndint",
        "ftst",
        "fwait",
        "fnstsw word ptr [{frame}]",
        "fwait",
        "mov dl, byte ptr [{frame} + 1]",
        "fxch st(1)",
        "fsub st(0), st(1)",
        "ftst",
        "fwait",
        "fnstsw word ptr [{frame}]",
        "fabs",
        "f2xm1",
        "fnstsw ax",
        "fstp tbyte ptr [{operands}]",
        "fstp tbyte ptr [{operands} + 10]",
        "mov dh, 0",
        "jmp 5f",
        "2:",
        // POP EAX discards the internal return address in the original.
        "ftst",
        "fwait",
        "fnstsw word ptr [{frame}]",
        "fwait",
        "test byte ptr [{frame} + 1], 1",
        "jnz 3f",
        "fstp st(0)",
        "fld tbyte ptr [{operands} + 20]",
        "test dh, dh",
        "jz 4f",
        "fchs",
        "jmp 4f",
        "3:",
        "mov byte ptr [{frame} + 16], 4",
        // JMP at RVA 0x3504a executes exp_zero at RVA 0x343b6.
        "fstp st(0)",
        "fldz",
        "4:",
        "fnstsw ax",
        "fstp tbyte ptr [{operands}]",
        "mov dh, 1",
        "5:";
        operands = in(reg) operands.as_mut_ptr(),
        frame = in(reg) frame.as_mut_ptr(),
        inout("dx") registers => exit_registers,
        out("ax") status
    );
    let [exit_dl, outer_return] = exit_registers.to_le_bytes();
    *dl = exit_dl;
    (
        operands[0],
        (outer_return == 0).then_some(operands[1]),
        status,
    )
}

/// Control.dll RVA 0x343b6. Replace ST(0) with positive zero.
pub fn exp_zero(value: crate::Real) -> (crate::Real, u16) {
    let mut result = value;
    let status: u16;
    x87!(
        "fld tbyte ptr [{result}]",
        "fstp st(0)",
        "fldz",
        "fnstsw ax",
        "fstp tbyte ptr [{result}]";
        result = in(reg) result.as_mut_ptr(), out("ax") status
    );
    (result, status)
}
