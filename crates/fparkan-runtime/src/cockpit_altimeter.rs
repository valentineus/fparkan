//! The cockpit altimeter samples the controlled object's origin in world space.

use crate::{Engine, StartingCockpit};
use fparkan_world::transform_state;
use fparkan_x87::{iron3d::altitude_3fa4a, X87Stack};

/// The signed reading and the first visible scanline of the altitude scale.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Altimeter {
    pub altitude: i32,
    pub scale_top: u32,
}

impl Altimeter {
    pub const SCALE_HEIGHT: u32 = 105;

    // iron3d.dll RVA 0x3fa10 @0x3fa4a..0x3fa70 and @0x3fb8f..0x3fbd9.
    fn from_elevations(stack: &mut X87Stack, level: u32, z: u32) -> Self {
        let altitude = altitude_3fa4a(stack, level, z) as i32;
        let ecx = altitude.wrapping_add(100).wrapping_mul(100);
        let mut edx = ((i64::from(ecx) * 0x51eb851f) >> 32) as i32;
        edx >>= 6;
        edx += ((edx as u32) >> 31) as i32;
        if edx < 0 {
            edx = 0;
        } else if edx > 100 {
            edx = 100;
        }
        let ecx = (100 - edx) * Self::SCALE_HEIGHT as i32;
        let mut edx = ((i64::from(ecx) * 0x51eb851f) >> 32) as i32;
        edx >>= 5;
        edx += ((edx as u32) >> 31) as i32;
        Self {
            altitude,
            scale_top: edx as u32,
        }
    }

    // iron3d.dll RVA 0x3fa10 @0x3fa72..0x3facd.
    pub fn number_3fa72(altitude: i32) -> String {
        let mut edx = altitude;
        if edx < 0 {
            edx = edx.wrapping_neg();
        }
        let mut ecx = 0_i32;
        loop {
            edx = ((i64::from(edx) * 0x66666667) >> 32) as i32;
            edx >>= 2;
            edx += ((edx as u32) >> 31) as i32;
            ecx += 1;
            if edx == 0 {
                break;
            }
        }
        if altitude < 0 {
            ecx += 1;
        }

        let length = ecx as usize;
        let mut buffer = [0_u8; 12];
        buffer[ecx as usize] = 0;
        ecx -= 1;
        let mut eax = altitude;
        if eax < 0 {
            eax = eax.wrapping_neg();
        }
        loop {
            let edx = eax % 10;
            eax /= 10;
            buffer[ecx as usize] = (edx as u8).wrapping_add(b'0');
            ecx -= 1;
            if eax == 0 {
                break;
            }
        }
        if altitude < 0 {
            buffer[ecx as usize] = b'-';
        }
        String::from_utf8(buffer[..length].to_vec()).expect("altimeter ASCII digits")
    }
}

/// Reads the altimeter for the active hero or boarded vehicle.
#[must_use]
pub fn cockpit_altimeter(
    engine: &Engine,
    cockpit: StartingCockpit,
    level: u32,
    stack: &mut X87Stack,
) -> Option<Altimeter> {
    let pose = transform_state(&engine.world, cockpit.handle).ok()?;
    let z = pose.position[2];
    let (sw, tw) = (stack.status, stack.tags);
    let reading = Altimeter::from_elevations(stack, level, z);
    if std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref() == Some(std::ffi::OsStr::new("1"))
    {
        eprintln!(
            "ngi32_coverage iron3d_altimeter level={level:08x} z={z:08x} altitude={:08x} top={:08x} before={sw:04x}/{tw:04x} after={:04x}/{:04x}",
            reading.altitude, reading.scale_top, stack.status, stack.tags
        );
    }
    Some(reading)
}

#[cfg(test)]
mod tests;
