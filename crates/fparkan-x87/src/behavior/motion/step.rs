//! Behavior.dll movement step and the native services it calls.

use crate::X87Stack;

mod frame;
mod steering;

pub use frame::{read_pose_1bb70, read_pose_1bbe0, sample_frame_14bd0};
pub use steering::{angle_212a0, steer_1f950};

/// Floating-point state shared with the native services. The normalization cell
/// is Ngi32.dll +0x3722c and `errno` is the shared CRT error cell.
pub struct MotionFp<'a> {
    pub stack: &'a mut X87Stack,
    pub mxcsr: &'a mut u32,
    pub normalize_cell: &'a mut u32,
    pub errno: &'a mut u32,
}

/// Addresses are native 32-bit identities. Reads and writes resolve them in
/// the caller's object space. Each method represents the named virtual call.
pub trait MotionHost {
    type Error;

    fn read_word(&mut self, address: u32, offset: u32) -> Result<u32, Self::Error>;
    fn write_word(&mut self, address: u32, offset: u32, value: u32) -> Result<(), Self::Error>;
    fn query(
        &mut self,
        object: u32,
        iid: u32,
        fp: &mut MotionFp<'_>,
    ) -> Result<Option<u32>, Self::Error>;
    fn matrix(&mut self, object: u32, kind: u32, fp: &mut MotionFp<'_>)
        -> Result<u32, Self::Error>;
    fn scene_sample(
        &mut self,
        scene: u32,
        kind: u32,
        fp: &mut MotionFp<'_>,
    ) -> Result<u32, Self::Error>;
    fn fast_transform(
        &mut self,
        vector: &mut [u32; 3],
        fp: &mut MotionFp<'_>,
    ) -> Result<(), Self::Error>;
    fn physics_sample(
        &mut self,
        physics: u32,
        kind: u32,
        fp: &mut MotionFp<'_>,
    ) -> Result<u32, Self::Error>;
    fn owner_value(&mut self, owner: u32, fp: &mut MotionFp<'_>) -> Result<u32, Self::Error>;
    fn scene_link(&mut self, scene: u32, fp: &mut MotionFp<'_>)
        -> Result<Option<u32>, Self::Error>;
    fn scene_target(&mut self, scene: u32, fp: &mut MotionFp<'_>) -> Result<u32, Self::Error>;
    fn interface_status(
        &mut self,
        interface: u32,
        fp: &mut MotionFp<'_>,
    ) -> Result<u32, Self::Error>;
    fn interface_value(
        &mut self,
        interface: u32,
        position: &mut [u32; 3],
        target: u32,
        fp: &mut MotionFp<'_>,
    ) -> Result<u32, Self::Error>;
    fn transition(
        &mut self,
        state: &mut [u32; 79],
        fp: &mut MotionFp<'_>,
    ) -> Result<(), Self::Error>;
    fn command(
        &mut self,
        physics: u32,
        slot: u32,
        command: &mut [u32; 3],
        fp: &mut MotionFp<'_>,
    ) -> Result<(), Self::Error>;
}

// Behavior.dll RVA 0x14630. The step calls it with its receiver at +4.
fn owner_14630(receiver: &[u32]) -> u32 {
    receiver[0x20 / 4]
}

fn physics<H: MotionHost>(state: &[u32; 79], host: &mut H) -> Result<u32, H::Error> {
    let owner = owner_14630(&state[1..]);
    host.read_word(owner, 0x64)
}

// The local frame is copied by words. Its last two bytes are never read by
// 0x1fc00, which copies only the two flag bytes at +0x134.
fn read_vector<H: MotionHost>(host: &mut H, address: u32) -> Result<[u32; 3], H::Error> {
    Ok([
        host.read_word(address, 0)?,
        host.read_word(address, 4)?,
        host.read_word(address, 8)?,
    ])
}

fn stop_commands<H: MotionHost>(
    state: &[u32; 79],
    host: &mut H,
    fp: &mut MotionFp<'_>,
) -> Result<(), H::Error> {
    let mut command = [0; 3];
    let p = physics(state, host)?;
    host.command(p, 0x14, &mut command, fp)?;
    let p = physics(state, host)?;
    host.command(p, 0x10, &mut command, fp)
}

fn difference(input: [u32; 3], origin: [u32; 3], stack: &mut X87Stack) -> [u32; 3] {
    let mut result = [0; 3];
    x87!(@stack stack;
        "fld dword ptr [{input}]", "fsub dword ptr [{origin}]", "fstp dword ptr [{out}]",
        "fld dword ptr [{input} + 4]", "fsub dword ptr [{origin} + 4]", "fstp dword ptr [{out} + 4]",
        "fld dword ptr [{input} + 8]", "fsub dword ptr [{origin} + 8]", "fstp dword ptr [{out} + 8]";
        input = in(reg) input.as_ptr(), origin = in(reg) origin.as_ptr(), out = in(reg) result.as_mut_ptr()
    );
    result
}

#[cfg(test)]
fn check_stack(stack: &X87Stack, stage: &str) {
    assert_eq!(
        stack.status & 0x40,
        0,
        "{stage}: status={:04x}, tags={:04x}",
        stack.status,
        stack.tags
    );
}

/// Behavior.dll RVA 0x1fc00. `argument` is the unchanged stack argument of
/// 0x0cad0. Native pointers in the receiver are resolved through `host`.
pub fn move_1fc00<H: MotionHost>(
    state: &mut [u32; 79],
    argument: u32,
    host: &mut H,
    fp: &mut MotionFp<'_>,
) -> Result<(), H::Error> {
    let root = owner_14630(&state[1..]);
    let source = host.read_word(root, 0x5c)?;
    read_pose_1bb70(host, root.wrapping_add(0x5fc), source, fp)?;
    let root = owner_14630(&state[1..]);
    let source = host.read_word(root, 0x5c)?;
    read_pose_1bbe0(host, root.wrapping_add(0x5fc), source, fp)?;

    let root = owner_14630(&state[1..]);
    let mut limits = [0; 6];
    for i in [0, 1, 4, 5] {
        limits[i] = host.read_word(root, 0x614 + 4 * i as u32)?;
    }
    super::prepare_limits_1f4b0((&mut state[..57]).try_into().unwrap(), &limits, fp.stack);
    #[cfg(test)]
    check_stack(fp.stack, "limits");

    let root = owner_14630(&state[1..]);
    let frame = sample_frame_14bd0(host, root, fp)?;
    let p = physics(state, host)?;
    let time = host.physics_sample(p, 0x65, fp)?;
    let elapsed = host.read_word(time, 0)?;
    fp.stack.fld_m32(elapsed);
    fp.stack.fmul_m32(0x3a83_126f);
    state[0xec / 4] = argument;
    state[0xe4 / 4] = 0;
    state[0xe8 / 4] = 0;
    state[0xf0 / 4..0x134 / 4].copy_from_slice(&frame[..17]);
    state[0x134 / 4] = (state[0x134 / 4] & 0xffff_0000) | (frame[17] & 0xffff);
    let elapsed = fp.stack.fstp_m32();
    state[0x138 / 4] = elapsed;

    if matches!(state[0x28 / 4], 0 | 2) {
        if (state[0x30 / 4] as i32) <= 0 {
            return stop_commands(state, host, fp);
        }
        state[0x28 / 4] = 1;
        state[0x40 / 4..0x4c / 4].copy_from_slice(&frame[..3]);
        let source = state[0x38 / 4];
        let position = read_vector(host, source)?;
        state[0x4c / 4..0x58 / 4].copy_from_slice(&position);
        state[0x58 / 4] = host.read_word(source, 0x14)?;
        state[0x5c / 4] = host.read_word(source, 0x0c)?;
        let origin: [u32; 3] = state[0x40 / 4..0x4c / 4].try_into().unwrap();
        let delta = difference(position, origin, fp.stack);
        state[0x60 / 4..0x6c / 4].copy_from_slice(&delta);
        let direction = steering::normalize_21070(&delta, fp);
        #[cfg(test)]
        check_stack(fp.stack, "initialize normalize");
        state[0x6c / 4..0x78 / 4].copy_from_slice(&direction);
        crate::behavior::length_xy_on_stack(fp.stack, &delta);
        state[0x78 / 4] = fp.stack.fstp_m32();
        state[0x7c / 4] = 0x4020_0000;
        state[0x80 / 4] = 0x3f80_0000;
    }

    if state[0x28 / 4] == 1 {
        let velocity: [u32; 3] = frame[..3].try_into().unwrap();
        let object: &[u32; 57] = state[..57].try_into().unwrap();
        if super::continue_motion_20090(object, &velocity, fp.stack) {
            #[cfg(test)]
            check_stack(fp.stack, "continue");
            host.transition(state, fp)?;
            if state[0x30 / 4] == 0 {
                state[0x28 / 4] = 2;
                return stop_commands(state, host, fp);
            }
            state.copy_within(0x4c / 4..0x58 / 4, 0x40 / 4);
            let source = state[0x38 / 4];
            let position = read_vector(host, source)?;
            state[0x4c / 4..0x58 / 4].copy_from_slice(&position);
            state[0x58 / 4] = host.read_word(source, 0x14)?;
            state[0x5c / 4] = host.read_word(source, 0x0c)?;
            let origin: [u32; 3] = state[0x40 / 4..0x4c / 4].try_into().unwrap();
            let delta = difference(position, origin, fp.stack);
            state[0x60 / 4..0x6c / 4].copy_from_slice(&delta);
            let direction = steering::normalize_21070(&delta, fp);
            #[cfg(test)]
            check_stack(fp.stack, "transition normalize");
            state[0x6c / 4..0x78 / 4].copy_from_slice(&direction);
            crate::behavior::length_xy_on_stack(fp.stack, &delta);
            state[0x78 / 4] = fp.stack.fstp_m32();
            state[0x7c / 4] = 0x4020_0000;
            state[0x80 / 4] = 0x3f80_0000;
        }
    }
    let source = state[0x38 / 4];
    let source_xy = [
        host.read_word(source, 0)?,
        host.read_word(source, 4)?,
        0,
        0,
        0,
        0,
    ];
    let velocity: [u32; 3] = frame[..3].try_into().unwrap();
    let mut projection = [0; 3];
    let object: &[u32; 57] = state[..57].try_into().unwrap();
    super::project_motion_1f8c0(object, &source_xy, &velocity, &mut projection, fp.stack);
    #[cfg(test)]
    check_stack(fp.stack, "projection");
    crate::behavior::length_xy_on_stack(fp.stack, &projection);
    let length = fp.stack.fstp_m32();
    let normal = steering::normalize_21070(&projection, fp);
    #[cfg(test)]
    check_stack(fp.stack, "projection normalize");
    steer_1f950(state, elapsed, &frame, &normal, length, host, fp)
}

#[cfg(test)]
mod tests;
