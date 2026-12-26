//! Control.dll weapon scene lookup and target-position extraction.

use crate::X87Stack;

/// The words at weapon +0x108 and +0x10c. They may change during callbacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeaponTargetSource {
    pub pair: [u32; 2],
}

/// Addresses of the two Control.dll context objects passed to slot +0x0c.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetContext {
    Temporary,
    World,
}

impl TargetContext {
    pub const fn rva(self) -> u32 {
        match self {
            Self::Temporary => 0x48238,
            Self::World => 0x48348,
        }
    }
}

/// A temporary pair has a zero second word. A weapon pair aliases the
/// original +0x108/+0x10c words, including writes made by the callback.
pub enum TargetPair<'a> {
    Weapon(&'a mut [u32; 2]),
    Temporary(&'a mut [u32; 2]),
}

/// The scene's slot +0x20 returns a matrix pointer through its last argument.
/// Its return value is ignored by 0x2a8c0.
pub struct TargetTransform<'a> {
    pub status: u32,
    pub matrix: Option<&'a [u32; 16]>,
}

/// The external calls made by 0x2a8c0. A callback may update the source or the
/// x87 state before control returns to the caller.
pub trait WeaponTargetHost {
    type Scene: Copy;
    type Interface: Copy;

    fn lookup(
        &mut self,
        id: u32,
        source: &mut WeaponTargetSource,
        stack: &mut X87Stack,
    ) -> Option<Self::Scene>;

    fn query(
        &mut self,
        scene: Self::Scene,
        selector: u32,
        output: &mut Option<Self::Interface>,
        source: &mut WeaponTargetSource,
        stack: &mut X87Stack,
    ) -> u32;

    fn interface_target(
        &mut self,
        interface: Self::Interface,
        pair: TargetPair<'_>,
        selector: u32,
        output: &mut [u32; 3],
        context: TargetContext,
        stack: &mut X87Stack,
    ) -> u32;

    fn scene_transform(
        &mut self,
        scene: Self::Scene,
        selector: u32,
        source: &mut WeaponTargetSource,
        stack: &mut X87Stack,
    ) -> TargetTransform<'_>;
}

/// A null pointer returned in a path where the native code dereferences it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponTargetError {
    MissingInterface(TargetContext),
    MissingMatrix,
}

impl WeaponTargetError {
    pub const fn rva(self) -> u32 {
        match self {
            Self::MissingInterface(TargetContext::World) => 0x2a953,
            Self::MissingInterface(TargetContext::Temporary) => 0x2a976,
            Self::MissingMatrix => 0x2a9bc,
        }
    }
}

/// Control.dll RVA 0x2a8c0. A miss leaves `output` unchanged. The returned
/// scene is the original lookup result, and no reference is acquired for it.
pub fn weapon_target_2a8c0<H: WeaponTargetHost>(
    source: &mut WeaponTargetSource,
    output: &mut [u32; 3],
    host: &mut H,
    stack: &mut X87Stack,
) -> Result<Option<H::Scene>, WeaponTargetError> {
    let Some(scene) = host.lookup(source.pair[0], source, stack) else {
        return Ok(None);
    };

    let mut interface = None;
    if host.query(scene, 0x20, &mut interface, source, stack) != 0 {
        let mut value = [0; 3];
        if source.pair[0] == 0 || matches!(source.pair[1], 0xffff_fffe | 0xffff_ffff) {
            let mut pair = [source.pair[0], 0];
            host.interface_target(
                interface.ok_or(WeaponTargetError::MissingInterface(
                    TargetContext::Temporary,
                ))?,
                TargetPair::Temporary(&mut pair),
                2,
                &mut value,
                TargetContext::Temporary,
                stack,
            );
        } else {
            host.interface_target(
                interface.ok_or(WeaponTargetError::MissingInterface(TargetContext::World))?,
                TargetPair::Weapon(&mut source.pair),
                2,
                &mut value,
                TargetContext::World,
                stack,
            );
        }
        *output = value;
    } else {
        let transform = host.scene_transform(scene, 2, source, stack);
        let matrix = transform.matrix.ok_or(WeaponTargetError::MissingMatrix)?;
        stack.fld_m32(matrix[3]);
        let x = stack.fstp_m32();
        stack.fld_m32(matrix[7]);
        let y = stack.fstp_m32();
        stack.fld_m32(matrix[11]);
        output[0] = x;
        let z = stack.fstp_m32();
        output[1] = y;
        output[2] = z;
    }
    Ok(Some(scene))
}

#[cfg(test)]
mod tests;
