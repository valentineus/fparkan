//! AniMesh's event-4 mesh handler.

use crate::animesh_scene::setter::SceneArithmetic;
use crate::MshError;

pub mod finish;

/// A query at mesh vtable slot zero, including its writable destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshPrimaryQuery {
    Q06,
    Q18,
    Q0d,
    Q0e,
    Q0a,
    Q16,
    Q204,
    Q13,
}

const PRIMARY_QUERIES: [MeshPrimaryQuery; 8] = [
    MeshPrimaryQuery::Q06,
    MeshPrimaryQuery::Q18,
    MeshPrimaryQuery::Q0d,
    MeshPrimaryQuery::Q0e,
    MeshPrimaryQuery::Q0a,
    MeshPrimaryQuery::Q16,
    MeshPrimaryQuery::Q204,
    MeshPrimaryQuery::Q13,
];

impl MeshPrimaryQuery {
    /// Native interface ID.
    pub const fn id(self) -> u32 {
        match self {
            Self::Q06 => 6,
            Self::Q18 => 0x18,
            Self::Q0d => 0xd,
            Self::Q0e => 0xe,
            Self::Q0a => 0xa,
            Self::Q16 => 0x16,
            Self::Q204 => 0x204,
            Self::Q13 => 0x13,
        }
    }

    /// Destination in the live mesh, in bytes.
    pub const fn offset(self) -> u32 {
        match self {
            Self::Q06 => 0x1c,
            Self::Q18 => 0x20,
            Self::Q0d => 0x24,
            Self::Q0e => 0x28,
            Self::Q0a => 0x2c,
            Self::Q16 => 0x30,
            Self::Q204 => 0x34,
            Self::Q13 => 0x38,
        }
    }
}

// AniMesh.dll global +0x26008, initialized by 0x79d0.
const EVENT4_KEY: [u32; 5] = [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX];

/// All references resolve against the same live mesh. Query callbacks write
/// the named mesh fields directly and may leave those fields unchanged.
/// Associated values identify the actual receivers or slots in the host.
pub trait MeshEvent4Host {
    type Primary: Copy;
    type Shade: Copy;
    type Scene: Copy;
    type LightManager: Copy;
    type Settings: Copy;

    /// Read the current mesh vtable slot zero before each query.
    fn primary_slot_0(&self) -> Option<Self::Primary>;
    fn query_primary(
        &mut self,
        slot: Self::Primary,
        query: MeshPrimaryQuery,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError>;
    fn get_shade(
        &mut self,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<Self::Shade>, MshError>;
    /// Store mesh +0x3c, including a null result.
    fn store_shade(&mut self, shade: Option<Self::Shade>);
    /// Shade vtable slot zero, ID 0x21, writes mesh +0x40.
    fn query_shade_21(
        &mut self,
        shade: Self::Shade,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError>;
    fn current_scene(&self) -> Option<Self::Scene>;
    /// Invoke scene slot +0x20 with selector 2 and copy the returned live
    /// matrix to mesh +0x164 before returning. The source may alias the mesh.
    fn copy_scene_matrix_20(
        &mut self,
        scene: Self::Scene,
        selector: u32,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError>;
    /// Mesh slot +0x6c, with the mesh and the address of the native key.
    fn final_5970(
        &mut self,
        key: &[u32; 5],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError>;

    fn bounds_9510(&mut self, arithmetic: &mut SceneArithmetic<'_>) -> Result<(), MshError>;
    fn refresh_af10(&mut self, arithmetic: &mut SceneArithmetic<'_>) -> Result<u32, MshError>;
    fn scene_kind_2c(
        &mut self,
        scene: Self::Scene,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError>;
    fn store_light_enabled_201(&mut self, enabled: u8);
    fn current_light_manager(&self) -> Option<Self::LightManager>;
    fn allocate_light_30(
        &mut self,
        manager: Self::LightManager,
        selector: u32,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError>;
    fn store_light_handle(&mut self, row: usize, handle: u32);
    fn light_handle(&self, row: usize) -> u32;
    fn light_flags_34(
        &mut self,
        manager: Self::LightManager,
        handle: u32,
        flags: u32,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError>;
    fn light_mode_18(
        &mut self,
        manager: Self::LightManager,
        handle: u32,
        mode: u32,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError>;
    fn light_direction_24(
        &mut self,
        manager: Self::LightManager,
        handle: u32,
        mode: u32,
        direction: [u32; 3],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError>;
    fn light_finish_48(
        &mut self,
        manager: Self::LightManager,
        handle: u32,
        zero: u32,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError>;
    fn create_settings(
        &mut self,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<Self::Settings>, MshError>;
    /// Settings slot +0x0c. The return value is independent of the output word.
    /// Leave `output` as None if no backing word has been established.
    fn read_setting_0c(
        &mut self,
        settings: Self::Settings,
        selector: u32,
        output: &mut Option<u32>,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError>;
    fn store_cell_225e8(&mut self, value: u32);
    /// Mesh slot +0x70, with its original mode, direction, color and factor.
    fn finish_70(
        &mut self,
        mode: u32,
        direction: [u32; 3],
        color: [u32; 4],
        factor: u32,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError>;
}

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const NEG_ONE: u32 = 0xbf80_0000;
const DIRECTIONS: [[u32; 3]; 8] = [
    [ZERO, NEG_ONE, ZERO],
    [ZERO, ONE, ZERO],
    [ONE, ZERO, ZERO],
    [NEG_ONE, ZERO, ZERO],
    [ZERO, ZERO, NEG_ONE],
    [ZERO, ZERO, ONE],
    [NEG_ONE, ONE, NEG_ONE],
    [ONE, NEG_ONE, ONE],
];

fn missing(rva: u32, field: &str) -> MshError {
    MshError::InvalidGeometry(format!("AniMesh.dll RVA {rva:#x}: missing {field}"))
}

fn light_manager<H: MeshEvent4Host>(host: &H, rva: u32) -> Result<H::LightManager, MshError> {
    host.current_light_manager()
        .ok_or_else(|| missing(rva, "light manager"))
}

/// AniMesh.dll RVA 0x6fc0, event 4. Calls use one live receiver and one
/// arithmetic state. A failed callback leaves preceding writes visible.
///
/// # Errors
/// Propagates receiver failures and reports a missing native receiver or an
/// unavailable settings output at the corresponding instruction boundary.
pub fn mesh_event_4_6fc0(
    payload: u32,
    host: &mut impl MeshEvent4Host,
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<u32, MshError> {
    if payload == 0 {
        for (i, query) in PRIMARY_QUERIES.into_iter().enumerate() {
            let slot = host
                .primary_slot_0()
                .ok_or_else(|| missing(0x7004 + 0xf * i as u32, "mesh slot zero"))?;
            host.query_primary(slot, query, arithmetic)?;
        }
        let shade = host.get_shade(arithmetic)?;
        host.store_shade(shade);
        let shade = shade.ok_or_else(|| missing(0x707a, "shade"))?;
        host.query_shade_21(shade, arithmetic)?;
        let scene = host
            .current_scene()
            .ok_or_else(|| missing(0x708f, "scene"))?;
        host.copy_scene_matrix_20(scene, 2, arithmetic)?;
        return host.final_5970(&EVENT4_KEY, arithmetic);
    }

    host.bounds_9510(arithmetic)?;
    host.refresh_af10(arithmetic)?;
    let scene = host
        .current_scene()
        .ok_or_else(|| missing(0x70cc, "scene"))?;
    let kind = host.scene_kind_2c(scene, arithmetic)?;
    let enabled = matches!(kind, 2..=4);
    host.store_light_enabled_201(u8::from(enabled));
    if enabled {
        for (row, direction) in DIRECTIONS.into_iter().enumerate() {
            let manager = light_manager(host, 0x7108)?;
            let allocated = host.allocate_light_30(manager, 3, arithmetic)?;
            host.store_light_handle(row, allocated);
            let mode = u32::from(row >= 6);
            let flags = if mode == 0 { 0x8000_0000 } else { 0x8400_0000 };
            let manager = light_manager(host, if mode == 0 { 0x7129 } else { 0x7141 })?;
            host.light_flags_34(manager, allocated, flags, arithmetic)?;
            let manager = light_manager(host, if mode == 0 { 0x7133 } else { 0x714b })?;
            let handle = host.light_handle(row);
            host.light_mode_18(manager, handle, mode, arithmetic)?;
            let manager = light_manager(host, 0x715c)?;
            let handle = host.light_handle(row);
            host.light_direction_24(manager, handle, 0, direction, arithmetic)?;
            let manager = light_manager(host, 0x7184)?;
            let handle = host.light_handle(row);
            host.light_finish_48(manager, handle, 0, arithmetic)?;
        }
    }
    let settings = host
        .create_settings(arithmetic)?
        .ok_or_else(|| missing(0x71a1, "settings"))?;
    let mut output = None;
    host.read_setting_0c(settings, 0x0008_001e, &mut output, arithmetic)?;
    let value = output.ok_or_else(|| missing(0x71cf, "settings output word"))?;
    host.store_cell_225e8(if value == 0 { 2 } else { 1 });
    host.finish_70(
        0,
        [NEG_ONE, ONE, NEG_ONE],
        [0x3e80_0000, 0x3e80_0000, 0x3e80_0000, ONE],
        0x3eb3_3333,
        arithmetic,
    )
}

#[cfg(test)]
mod tests;
