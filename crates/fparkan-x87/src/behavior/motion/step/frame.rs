use super::{read_vector, MotionFp, MotionHost};

// Copy order follows the loads and stores in 0x1bb70 and 0x1bbe0.
fn copy_matrix<H: MotionHost>(
    host: &mut H,
    destination: u32,
    dst: u32,
    matrix: u32,
) -> Result<(), H::Error> {
    let a = host.read_word(matrix, 0x1c)?;
    let b = host.read_word(matrix, 0x10)?;
    host.write_word(destination, dst, a)?;
    let c = host.read_word(matrix, 0x18)?;
    host.write_word(destination, dst + 4, b)?;
    let d = host.read_word(matrix, 0x20)?;
    host.write_word(destination, dst + 8, c)?;
    let e = host.read_word(matrix, 0x2c)?;
    host.write_word(destination, dst + 12, d)?;
    let f = host.read_word(matrix, 4)?;
    host.write_word(destination, dst + 16, e)?;
    host.write_word(destination, dst + 20, f)
}

/// Behavior.dll RVA 0x1bb70. A failed IID 0x0a query leaves the destination
/// untouched. The matrix is obtained through slot +0x34 with kind 0x11.
pub fn read_pose_1bb70<H: MotionHost>(
    host: &mut H,
    destination: u32,
    source: u32,
    fp: &mut MotionFp<'_>,
) -> Result<bool, H::Error> {
    let Some(interface) = host.query(source, 0x0a, fp)? else {
        return Ok(false);
    };
    let matrix = host.matrix(interface, 0x11, fp)?;
    copy_matrix(host, destination, 0, matrix)?;
    Ok(true)
}

/// Behavior.dll RVA 0x1bbe0. Kind 0x12 is copied to +0x18 and then +0.
pub fn read_pose_1bbe0<H: MotionHost>(
    host: &mut H,
    destination: u32,
    source: u32,
    fp: &mut MotionFp<'_>,
) -> Result<bool, H::Error> {
    let Some(interface) = host.query(source, 0x0a, fp)? else {
        return Ok(false);
    };
    let matrix = host.matrix(interface, 0x12, fp)?;
    copy_matrix(host, destination, 0x18, matrix)?;
    copy_matrix(host, destination, 0, matrix)?;
    Ok(true)
}

/// Behavior.dll RVA 0x14bd0. The 0x48-byte output contains position, physics
/// velocity, transformed direction, and the optional scene interface values.
/// The high half of the final word is an uninitialized native stack slot and
/// is not consumed by the movement step.
pub fn sample_frame_14bd0<H: MotionHost>(
    host: &mut H,
    owner: u32,
    fp: &mut MotionFp<'_>,
) -> Result<[u32; 18], H::Error> {
    let mut frame = [0; 18];
    frame[10..14].fill(u32::MAX);
    let scene = host.read_word(owner, 0x5c)?;
    let matrix = host.scene_sample(scene, 2, fp)?;
    for (i, offset) in [
        (0, 0x0c),
        (1, 0x1c),
        (2, 0x2c),
        (6, 4),
        (7, 0x14),
        (8, 0x24),
    ] {
        frame[i] = host.read_word(matrix, offset)?;
    }
    let mut direction: [u32; 3] = frame[6..9].try_into().unwrap();
    host.fast_transform(&mut direction, fp)?;
    frame[6..9].copy_from_slice(&direction);
    let physics = host.read_word(owner, 0x64)?;
    let velocity = host.physics_sample(physics, 0x27, fp)?;
    frame[3..6].copy_from_slice(&read_vector(host, velocity)?);
    let object = host.read_word(owner, 0x34)?;
    frame[9] = host.owner_value(object, fp)?;
    let scene = host.read_word(owner, 0x5c)?;
    let Some(link) = host.scene_link(scene, fp)? else {
        return Ok(frame);
    };
    let Some(interface) = host.query(link, 0x10, fp)? else {
        return Ok(frame);
    };
    let status = host.interface_status(interface, fp)?;
    if status & 0x8000_0000 == 0 {
        return Ok(frame);
    }
    let Some(target_interface) = host.query(link, 0x303, fp)? else {
        return Ok(frame);
    };
    let scene = host.read_word(owner, 0x5c)?;
    let target = host.scene_target(scene, fp)?;
    let mut position: [u32; 3] = frame[0..3].try_into().unwrap();
    let value = host.interface_value(target_interface, &mut position, target, fp)?;
    frame[0..3].copy_from_slice(&position);
    frame[12] = status;
    frame[13] = value;
    Ok(frame)
}
