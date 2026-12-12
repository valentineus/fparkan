//! Terrain.dll object types queried by World3D during registration.

/// Terrain.dll RVA 0x13520, vtable 0x64474 + 0x2c.
pub fn landscape_kind() -> u32 {
    1
}

/// Terrain.dll RVA 0x33ae0, vtable 0x6551c + 0x2c.
pub fn building_kind() -> u32 {
    3
}

/// Terrain.dll RVA 0x41e00, vtable 0x65a08 + 0x2c.
pub fn atmosphere_kind() -> u32 {
    7
}

/// Terrain.dll RVA 0x4fb10, vtable 0x66558 + 0x2c.
pub fn camera_kind() -> u32 {
    5
}
