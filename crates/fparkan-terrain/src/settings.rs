use std::ffi::CStr;

#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Settings {
    pub vtable: u32,
    pub values: [u32; 36],
    pub enabled: [u8; 36],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Descriptor {
    pub name: [u8; 20],
    pub kind: u32,
    pub low: u32,
    pub high: u32,
    pub flags: u32,
}

// Terrain.dll RVA 0x37f60
pub fn init_descriptors(rows: &mut [Descriptor; 36]) -> &mut Descriptor {
    let name = c"ForceSWFog".to_bytes_with_nul();
    rows[0].name[..name.len()].copy_from_slice(name);
    let name = c"LightingOn".to_bytes_with_nul();
    rows[1].name[..name.len()].copy_from_slice(name);
    rows[0].kind = 2;
    rows[0].low = 0;
    rows[0].high = 1;
    rows[0].flags = 0;
    let name = c"SpecularsOn".to_bytes_with_nul();
    rows[2].name[..name.len()].copy_from_slice(name);
    rows[1].kind = 2;
    rows[1].low = 0;
    rows[1].high = 1;
    rows[1].flags = 1;
    rows[2].kind = 2;
    rows[2].low = 0;
    rows[2].high = 1;
    rows[2].flags = 1;
    init_flag(&mut rows[3], c"EmulatePointLight", 2, 1);
    init_flag(&mut rows[4], c"MicroTexturingOn", 2, 2);
    init_range(
        &mut rows[5],
        c"MicroTexScale",
        0,
        0x3c23_d70a,
        0x3dcc_cccd,
        0,
    );
    init_range(&mut rows[6], c"MaxShadowsQty", 1, 0, 0x1c, 1);
    init_range(&mut rows[7], c"RobotDetail", 0, 0x3f00_0000, 0x4000_0000, 3);
    init_flag(&mut rows[8], c"RobotBestLOD", 2, 3);
    init_flag(&mut rows[9], c"RobShadowsOn", 2, 1);
    init_range(
        &mut rows[10],
        c"RobShadowDetail",
        0,
        0x3f00_0000,
        0x4000_0000,
        1,
    );
    init_range(&mut rows[11], c"RobShadowBestLOD", 1, 3, 0, 1);
    init_range(&mut rows[12], c"RobShdwRefreshMask", 1, 0, 2, 1);
    init_range(&mut rows[13], c"RobShadowSmooth", 1, 0, 2, 1);
    init_range(
        &mut rows[14],
        c"BuildingDetail",
        0,
        0x3f00_0000,
        0x4000_0000,
        3,
    );
    init_flag(&mut rows[15], c"BldShadowsOn", 2, 0);
    init_range(
        &mut rows[16],
        c"BldShadowDetail",
        0,
        0x3f00_0000,
        0x4000_0000,
        1,
    );
    init_range(&mut rows[17], c"BldShadowBestLOD", 1, 3, 0, 1);
    init_range(&mut rows[18], c"BldShdwRefreshMask", 1, 0, 2, 1);
    init_range(&mut rows[19], c"BldShadowSmooth", 1, 0, 2, 1);
    init_flag(&mut rows[20], c"AtmCloudsOn", 2, 2);
    init_flag(&mut rows[21], c"AtmStarsOn", 2, 2);
    init_range(&mut rows[22], c"AtmSkyDetail", 1, 2, 4, 2);
    init_flag(&mut rows[23], c"LensFlareOn", 2, 0);
    init_flag(&mut rows[24], c"ContrLightOn", 2, 1);
    init_flag(&mut rows[25], c"UseEmbossBump", 2, 3);
    init_flag(&mut rows[26], c"UseReflections", 2, 3);
    init_flag(&mut rows[27], c"PortalNearDist", 0, 3);
    init_flag(&mut rows[28], c"PortalFarDist", 0, 3);
    init_flag(&mut rows[29], c"UseDXLighting", 2, 2);
    init_flag(&mut rows[30], c"UseEMBMReflections", 2, 2);
    init_flag(&mut rows[31], c"EMBMCoeff00", 0, 0);
    init_flag(&mut rows[32], c"EMBMCoeff11", 0, 0);
    init_flag(&mut rows[33], c"EMBMMaxVal", 1, 0);
    init_flag(&mut rows[34], c"EMBMBumpTile", 0, 0);
    init_flag(&mut rows[35], c"EMBMBumpMove", 1, 0)
}

// Terrain.dll RVA 0x382d0
pub fn init_flag<'a>(
    row: &'a mut Descriptor,
    name: &CStr,
    kind: u32,
    flags: u32,
) -> &'a mut Descriptor {
    let name = name.to_bytes_with_nul();
    row.name[..name.len()].copy_from_slice(name);
    row.flags = flags;
    row.kind = kind;
    row.low = 0;
    row.high = 1;
    row
}

// Terrain.dll RVA 0x38320
pub fn init_range<'a>(
    row: &'a mut Descriptor,
    name: &CStr,
    kind: u32,
    low: u32,
    high: u32,
    flags: u32,
) -> &'a mut Descriptor {
    let name = name.to_bytes_with_nul();
    row.name[..name.len()].copy_from_slice(name);
    row.low = low;
    row.kind = kind;
    row.flags = flags;
    row.high = high;
    row
}

// Terrain.dll RVA 0x38620
pub fn set_value(s: &mut Settings, index: u32, value: u32) -> u32 {
    let index = index as u16;
    s.values[usize::from(index)] = value;
    u32::from(index)
}

// Terrain.dll RVA 0x38640
pub fn get_value(s: &Settings, index: u32, out: &mut u32) -> u32 {
    let index = usize::from(index as u16);
    *out = s.values[index];
    u32::from(s.enabled[index])
}

// Terrain.dll RVA 0x38670
pub fn get_low(rows: &[Descriptor; 36], index: u32, out: &mut u32) -> u32 {
    let index = index as u16;
    *out = rows[usize::from(index)].low;
    u32::from(index) * 9
}

// Terrain.dll RVA 0x38690
pub fn get_high(rows: &[Descriptor; 36], index: u32, out: &mut u32) -> u32 {
    let index = index as u16;
    *out = rows[usize::from(index)].high;
    u32::from(index) * 9
}

// Terrain.dll RVA 0x386e0
pub fn get_kind(rows: &[Descriptor; 36], index: u32) -> u32 {
    rows[usize::from(index as u16)].kind
}

// Terrain.dll RVA 0x38700
pub fn defaults(s: &mut Settings) -> u32 {
    s.values[0] = 1;
    s.enabled[0] = 1;
    s.values[1] = 1;
    s.enabled[1] = 1;
    s.values[2] = 1;
    s.enabled[2] = 1;
    s.values[3] = 1;
    s.enabled[3] = 1;
    s.values[4] = 1;
    s.enabled[4] = 1;
    s.values[5] = 0x3d4c_cccd;
    s.enabled[5] = 1;
    s.values[6] = 0x14;
    s.enabled[6] = 1;
    s.values[7] = 0x3f80_0000;
    s.enabled[7] = 1;
    s.values[8] = 1;
    s.enabled[8] = 1;
    s.values[9] = 1;
    s.enabled[9] = 1;
    s.values[10] = 0x3f80_0000;
    s.enabled[10] = 1;
    s.values[11] = 1;
    s.enabled[11] = 1;
    s.values[12] = 1;
    s.enabled[12] = 1;
    s.values[13] = 1;
    s.enabled[13] = 1;
    s.values[14] = 0x3f80_0000;
    s.enabled[14] = 1;
    s.values[15] = 0;
    s.enabled[15] = 1;
    s.values[16] = 0x3f80_0000;
    s.enabled[16] = 1;
    s.values[17] = 1;
    s.enabled[17] = 1;
    s.values[18] = 3;
    s.enabled[18] = 1;
    s.values[19] = 0;
    s.values[29] = 0;
    s.values[30] = 0;
    s.enabled[19] = 1;
    s.values[20] = 1;
    s.enabled[20] = 1;
    s.values[21] = 1;
    s.enabled[21] = 1;
    s.values[22] = 4;
    s.enabled[22] = 1;
    s.values[23] = 1;
    s.enabled[23] = 1;
    s.values[24] = 1;
    s.enabled[24] = 1;
    s.values[25] = 1;
    s.enabled[25] = 1;
    s.values[26] = 1;
    s.enabled[26] = 1;
    s.values[27] = 0x4296_0000;
    s.enabled[27] = 1;
    s.values[28] = 0x42be_0000;
    s.enabled[28] = 1;
    s.enabled[29] = 1;
    s.enabled[30] = 1;
    s.values[31] = 0x3c23_d70a;
    s.enabled[31] = 1;
    s.values[32] = 0x3c23_d70a;
    s.enabled[32] = 1;
    s.values[33] = 0x40;
    s.enabled[33] = 1;
    s.values[34] = 0x42c8_0000;
    s.enabled[34] = 1;
    s.values[35] = 0x2710;
    s.enabled[35] = 1;
    1
}

// Terrain.dll RVA 0x38890
pub fn apply_preset(s: &mut Settings, preset: u32, self_va: u32) -> u32 {
    let eax = preset.wrapping_sub(1);
    if eax == 0 {
        s.values[3] = 1;
        s.values[4] = 1;
        s.values[7] = 0x3fc0_0000;
        s.values[8] = 1;
        s.values[9] = 1;
        s.values[10] = 0x3f80_0000;
        s.values[11] = 1;
        s.values[12] = 1;
        s.values[13] = 1;
        s.values[14] = 0x3f80_0000;
        s.values[20] = 1;
        s.values[21] = 1;
        s.values[24] = 1;
        return self_va;
    }

    let eax = eax.wrapping_sub(1);
    if eax == 0 {
        s.values[3] = 1;
        s.values[4] = 1;
        s.values[7] = 0x3f80_0000;
        s.values[8] = 1;
        s.values[9] = 1;
        s.values[10] = 0x3f00_0000;
        s.values[11] = 1;
        s.values[12] = 2;
        s.values[13] = 0;
        s.values[14] = 0x3f80_0000;
        s.values[20] = 1;
        s.values[21] = 0;
        s.values[24] = 0;
        return self_va;
    }

    let eax = eax.wrapping_sub(1);
    if eax != 0 {
        return eax;
    }

    s.values[3] = 0;
    s.values[4] = 0;
    s.values[7] = 0x3f00_0000;
    s.values[8] = 0;
    s.values[9] = 0;
    s.values[14] = 0x3f33_3333;
    s.values[20] = 0;
    s.values[21] = 0;
    s.values[24] = 0;
    self_va
}

// Terrain.dll RVA 0x38960
pub fn count() -> u32 {
    36
}

// Terrain.dll RVA 0x38970
pub fn query_interface(self_va: u32, id: u32, out: &mut u32) -> u32 {
    if id == 0 {
        *out = self_va;
        return 1;
    }
    if id == 7 {
        *out = self_va;
        return 1;
    }
    0
}

// Terrain.dll RVA 0x55270
pub fn release() -> u32 {
    0
}
