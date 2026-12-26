//! Publication of the selected scene ID to the current physical Control rows.

pub mod loaded;

/// The interfaces and owner fields read by iron3d.dll RVA 0x91cd0.
/// Each call observes the current owner. Callbacks may replace it.
pub trait AimTargetHost {
    type Scene: Copy;
    type Error;

    /// Read the selected Scene's slot +0x24.
    fn scene_id(&mut self, scene: Self::Scene) -> Result<u32, Self::Error>;
    /// Read owner +0x70 minus +0x6c in the 32-bit address space.
    fn row_span(&mut self) -> Result<u32, Self::Error>;
    /// Invoke the current Control's slot +0x50.
    fn physical_count(&mut self) -> Result<u32, Self::Error>;
    /// Read +8 of the current owner's logical record, with stride 0x24.
    fn physical_row(&mut self, logical: u32) -> Result<u32, Self::Error>;
    /// Invoke the current MAN's slot +0x18.
    fn manual_flags(&mut self, physical: u32) -> Result<u32, Self::Error>;
    /// Invoke the current Control's slot +0x34. Its native return is unused.
    fn publish(&mut self, physical: u32, id: u32, node: u32) -> Result<(), Self::Error>;
}

/// iron3d.dll RVA 0x91cd0. Publish the selected ID to each enabled physical row.
///
/// The return preserves EAX, including the low multiply result when the loop
/// does not execute. Errors stop at the failing host operation.
pub fn publish_aim_target<H: AimTargetHost>(
    scene: Option<H::Scene>,
    host: &mut H,
) -> Result<u32, H::Error> {
    let id = match scene {
        Some(scene) => host.scene_id(scene)?,
        None => 0,
    };
    let span = host.row_span()?;
    // The signed high multiply, shift and correction implement truncating /36.
    let count = (span as i32) / 0x24;
    if count <= 0 {
        return Ok(span.wrapping_mul(0x38e3_8e39));
    }
    for logical in 0..count as u32 {
        let physical_count = host.physical_count()? as i32;
        let physical = host.physical_row(logical)?;
        if (physical as i32) >= 0 && (physical as i32) < physical_count {
            if host.manual_flags(physical)? & 1 != 0 {
                host.publish(physical, id, 0)?;
            }
        }
    }
    Ok(count as u32)
}

#[cfg(test)]
mod tests;
