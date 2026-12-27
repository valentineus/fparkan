//! Terrain.dll's building loader entry point.

/// Terrain.dll RVA 0x32490, LoadBuilding.
///
/// The constructor receives the four original stack words. Its returned
/// address determines the scene interface, even if it differs from the
/// allocation. The wrapper performs no cleanup when construction fails.
pub fn load_building_32490(
    args: [u32; 4],
    allocate: impl FnOnce(u32, u32) -> u32,
    construct: impl FnOnce(u32, [u32; 4], u32) -> u32,
) -> u32 {
    let allocation = allocate(0x118, 0x32495);
    if allocation == 0 {
        return 0;
    }
    let building = construct(allocation, args, 0x324b7);
    if building == 0 {
        0
    } else {
        building.wrapping_add(8)
    }
}

#[cfg(test)]
#[path = "../../../tools/oracle/property.rs"]
mod property;

#[cfg(test)]
mod tests;
