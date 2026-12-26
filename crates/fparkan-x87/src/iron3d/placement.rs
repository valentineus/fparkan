//! Placement through iron3d.dll's ground query and scheme creation.

use crate::X87Stack;

/// The words following the matrix in the placement record.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacementFields<R = u32> {
    pub opaque_44: [u32; 3],
    pub raw_after_resource: u32,
    pub identity_or_clan_raw: u32,
    pub opaque_58: u32,
    pub resource: R,
    pub opaque_60: [u32; 3],
    pub argument: u32,
}

/// The matrix begins at +4 and its translation words are at +0x10/+0x20/+0x30.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacementRow<R = u32> {
    pub prefix: u32,
    pub matrix: [u32; 16],
    pub fields: PlacementFields<R>,
}

const _: () = {
    assert!(core::mem::size_of::<PlacementRow>() == 0x70);
    assert!(core::mem::offset_of!(PlacementRow, matrix) == 4);
    assert!(core::mem::offset_of!(PlacementRow, fields) == 0x44);
    assert!(core::mem::offset_of!(PlacementFields, raw_after_resource) == 0xc);
    assert!(core::mem::offset_of!(PlacementFields, identity_or_clan_raw) == 0x10);
    assert!(core::mem::offset_of!(PlacementFields, resource) == 0x18);
    assert!(core::mem::offset_of!(PlacementFields, argument) == 0x28);
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroundProbe {
    pub kind: u32,
    pub origin: [u32; 3],
    pub filter: [u32; 8],
}

/// The native query initializes the first five words. The remaining words are
/// written by the world provider and are otherwise uninitialized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroundHit {
    pub prefix: [u32; 5],
    pub tail: [Option<u32>; 4],
}

/// Arguments to CreateObjectFromScheme. The matrix and following fields refer
/// to the caller's record and may be modified by the callee.
pub struct SchemeCreation<'a, R = u32> {
    pub resource: R,
    pub matrix: &'a mut [u32; 16],
    pub fields: &'a mut PlacementFields<R>,
    pub raw_after_resource: u32,
    pub one: u32,
    pub outer: u32,
    pub argument: u32,
    pub flags: u32,
    pub identity_or_clan_raw: u32,
}

/// The game-owned calls and reads made by the two iron3d routines.
pub trait PlacementHost {
    type Game: Copy;
    type Context: Copy;
    type World: Copy;
    /// A native pointer word or the caller's already resolved resource handle.
    type Resource: Copy;
    type Error;

    fn game_5ba60(&mut self) -> Result<Self::Game, Self::Error>;
    fn context_1c(&mut self, game: Self::Game) -> Result<Self::Context, Self::Error>;
    fn probe_z_718_c(&mut self, context: Self::Context) -> Result<u32, Self::Error>;
    fn world_cd05e(&mut self) -> Result<Self::World, Self::Error>;
    fn ground_probe(
        &mut self,
        world: Self::World,
        row: &mut PlacementRow<Self::Resource>,
        stack: &mut X87Stack,
        request: &GroundProbe,
        hit: &mut GroundHit,
    ) -> Result<u32, Self::Error>;
    fn game_byte(&mut self, game: Self::Game, offset: u32) -> Result<u8, Self::Error>;
    fn create_object_from_scheme(
        &mut self,
        args: SchemeCreation<'_, Self::Resource>,
    ) -> Result<u32, Self::Error>;
    fn update_clan(
        &mut self,
        context: Self::Context,
        byte_offset: u32,
        one: u32,
        joint: u32,
    ) -> Result<(), Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacementError<E> {
    Host(E),
    /// The provider reported a hit without writing the word read by FLD.
    MissingHitZ {
        rva: u32,
    },
}

/// iron3d.dll RVA 0xa1470. Leaves the selected height in ST(0).
pub fn ground_height_a1470<H: PlacementHost>(
    host: &mut H,
    context: H::Context,
    row: &mut PlacementRow<H::Resource>,
    stack: &mut X87Stack,
    xy: [u32; 2],
    flags: [u8; 3],
) -> Result<(), PlacementError<H::Error>> {
    let z = host.probe_z_718_c(context).map_err(PlacementError::Host)?;
    stack.fld_m32(z);
    let z = stack.fstp_m32();
    let mut filter = [0; 8];
    filter[0] = 2;
    if flags[0] != 0 {
        filter[0] = 0xa;
    }
    if flags[1] != 0 {
        filter[0] |= 0x400;
    }
    if flags[2] != 0 {
        filter[0] |= 0x10;
    }
    let request = GroundProbe {
        kind: 2,
        origin: [xy[0], xy[1], z],
        filter,
    };
    let mut hit = GroundHit {
        prefix: [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX],
        tail: [None; 4],
    };
    let world = host.world_cd05e().map_err(PlacementError::Host)?;
    let result = host
        .ground_probe(world, row, stack, &request, &mut hit)
        .map_err(PlacementError::Host)?;
    let height = if result == 0 {
        0 // iron3d.dll RVA 0xe50a8
    } else {
        hit.tail[2].ok_or(PlacementError::MissingHitZ { rva: 0xa1518 })?
    };
    stack.fld_m32(height);
    Ok(())
}

/// iron3d.dll RVA 0x778d0. The low byte of DL controls the clan update.
pub fn place_778d0<H: PlacementHost>(
    host: &mut H,
    row: &mut PlacementRow<H::Resource>,
    stack: &mut X87Stack,
    update_clan: u8,
    outer: u32,
) -> Result<u32, PlacementError<H::Error>> {
    let game = host.game_5ba60().map_err(PlacementError::Host)?;
    let xy = [row.matrix[3], row.matrix[7]];
    let context = host.context_1c(game).map_err(PlacementError::Host)?;
    ground_height_a1470(host, context, row, stack, xy, [1, 0, 0])?;
    stack.fadd_m32(0x3f80_0000); // iron3d.dll RVA 0xe59cc
    row.matrix[11] = stack.fstp_m32();

    let mut flags = 0;
    if host.game_byte(game, 0xe4).map_err(PlacementError::Host)? == 0
        && row.fields.identity_or_clan_raw != u32::MAX
    {
        flags = 4;
    }
    if host.game_byte(game, 0xe5).map_err(PlacementError::Host)? == 0 {
        flags |= 8;
    }
    let args = SchemeCreation {
        resource: row.fields.resource,
        raw_after_resource: row.fields.raw_after_resource,
        one: 1,
        outer,
        argument: row.fields.argument,
        flags,
        identity_or_clan_raw: row.fields.identity_or_clan_raw,
        matrix: &mut row.matrix,
        fields: &mut row.fields,
    };
    let object = host
        .create_object_from_scheme(args)
        .map_err(PlacementError::Host)?;
    if update_clan != 0 {
        // Both words are read again after the creation call.
        let offset = row
            .fields
            .raw_after_resource
            .wrapping_mul(0x68)
            .wrapping_add(0x774);
        host.update_clan(context, offset, 1, row.fields.identity_or_clan_raw)
            .map_err(PlacementError::Host)?;
    }
    Ok(object)
}

#[cfg(test)]
mod tests;
