//! Control damage-stage arithmetic and provider-tree propagation.

use super::{
    checked_control_float, control_node_provider_row, ControlResourceAccessError,
    MissionControlDeviceTableState, MissionControlNodeProviderTableStatus,
};

mod cascade;

#[derive(Clone, Copy)]
enum StageUpdate {
    Explicit { effects: bool },
    LiveDamage,
}

pub(super) fn update_control_node_stage(
    table: &mut MissionControlDeviceTableState,
    key: u32,
    update_effects: bool,
) -> Result<bool, ControlResourceAccessError> {
    update_stage(
        table,
        key,
        StageUpdate::Explicit {
            effects: update_effects,
        },
    )
}

/// Control.dll RVA 0x11220, partial. The visible stage is bounded at 0x118b7
/// before the call to AniMesh. Effects and visibility callbacks are missing.
fn update_stage(
    table: &mut MissionControlDeviceTableState,
    key: u32,
    mode: StageUpdate,
) -> Result<bool, ControlResourceAccessError> {
    let rows = match &mut table.node_provider_status {
        MissionControlNodeProviderTableStatus::Available(rows) => rows,
        MissionControlNodeProviderTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::NodeProviderTableUnavailable(
                reason.clone(),
            ))
        }
    };
    let row_count = rows.len();
    let index = usize::try_from(key)
        .ok()
        .filter(|index| *index < row_count)
        .ok_or(ControlResourceAccessError::NodeProviderKeyOutOfRange { key, row_count })?;
    let row = &rows[index];
    let flags = row
        .current_flags
        .ok_or(ControlResourceAccessError::UnsupportedField {
            factory_tag: 0,
            field: "provider flags",
        })?;
    if flags & 0x1c0 != 0 {
        if flags & 0x10 == 0 {
            return Err(ControlResourceAccessError::UnsupportedNodeLifecycle { key });
        }
        if flags & 0xc0 != 0 {
            return Ok(false);
        }
    }
    let metadata = row
        .initial_mesh_state
        .ok_or(ControlResourceAccessError::UnsupportedField {
            factory_tag: 0,
            field: "provider mesh metadata",
        })?;
    let count = metadata.stage_count;
    if count == 0 {
        return Err(ControlResourceAccessError::InvalidNodeStageState { key });
    }
    let parent = if flags & 0x0c != 0 {
        Some(
            usize::try_from(metadata.parent_index)
                .ok()
                .and_then(|parent| rows.get(parent))
                .ok_or(ControlResourceAccessError::NodeProviderParentOutOfRange {
                    key,
                    parent_index: metadata.parent_index,
                    row_count,
                })?,
        )
    } else {
        None
    };
    let ratio_bits = if flags & 4 != 0 {
        parent
            .expect("parent validated for inheritance")
            .current_type1_value_bits
    } else {
        row.current_type1_value_bits
    };
    let ratio = checked_control_float(0, "provider stage ratio", f32::from_bits(ratio_bits))?;
    if !(0.0..=1.0).contains(&ratio) {
        return Err(ControlResourceAccessError::InvalidNodeStageState { key });
    }
    let stage = if flags & 8 != 0 {
        parent
            .expect("parent validated for inheritance")
            .current_stage
            .min(count)
    } else {
        let product = control_stage_product(count, ratio);
        count.wrapping_sub(product.ceil() as u64 as u32).min(count)
    };
    let changed = stage != row.current_stage;
    if changed {
        if matches!(mode, StageUpdate::Explicit { effects: true }) {
            return Err(ControlResourceAccessError::UnsupportedNodeEffects { key });
        }
        if matches!(mode, StageUpdate::Explicit { .. })
            && flags & 2 == 0
            && (stage == count || row.current_stage == count)
        {
            return Err(ControlResourceAccessError::UnsupportedNodeVisibility { key });
        }
        if row.mesh_state.is_none() {
            return Err(ControlResourceAccessError::UnsupportedField {
                factory_tag: 0,
                field: "model node state",
            });
        }
    }
    let row = &mut rows[index];
    row.current_type1_value_bits = ratio_bits;
    if changed {
        row.current_flags = Some(flags | 0x200);
        fparkan_msh::set_projected_stage(rows, key, stage.min(count - 1), |node| {
            node.mesh_state.as_mut()
        })
        .map_err(|_| ControlResourceAccessError::InvalidNodeStageState { key })?;
        rows[index].current_stage = stage;
    }
    rows[index].processed_amount_bits = rows[index].current_amount_bits;
    Ok(changed)
}

pub(super) fn propagate_control_node_stage(
    table: &mut MissionControlDeviceTableState,
    key: u32,
    update_effects: bool,
) -> Result<(), ControlResourceAccessError> {
    let mut updated = table.clone();
    propagate_control_node_stage_inner(&mut updated, key, update_effects)?;
    *table = updated;
    Ok(())
}

pub(super) fn propagate_control_node_stage_inner(
    table: &mut MissionControlDeviceTableState,
    key: u32,
    update_effects: bool,
) -> Result<(), ControlResourceAccessError> {
    cascade::propagate_table(
        table,
        key,
        StageUpdate::Explicit {
            effects: update_effects,
        },
    )
}

/// Applies the provider cascade after a live chassis section is exhausted.
/// Returns true if the cascade exhausted a critical descendant.
pub(super) fn propagate_chassis_damage(
    table: &mut MissionControlDeviceTableState,
    key: u32,
) -> Result<bool, ControlResourceAccessError> {
    let mut updated = table.clone();
    match cascade::propagate_table(&mut updated, key, StageUpdate::LiveDamage) {
        Ok(()) => {
            *table = updated;
            Ok(false)
        }
        Err(ControlResourceAccessError::UnsupportedNodeLifecycle { key: descendant })
            if descendant != key
                && control_node_provider_row(table, descendant)
                    .is_ok_and(|row| row.current_flags.is_some_and(|flags| flags & 0x11 == 1)) =>
        {
            Ok(true)
        }
        Err(reason) => Err(reason),
    }
}

pub(super) fn update_building_impact_stage(
    table: &mut MissionControlDeviceTableState,
    key: u32,
) -> Result<(), ControlResourceAccessError> {
    if control_node_provider_row(table, key)?
        .initial_mesh_state
        .is_some_and(|state| state.stage_count > 1)
    {
        update_stage(table, key, StageUpdate::LiveDamage)?;
    }
    Ok(())
}

fn control_stage_product(count: u32, ratio: f32) -> f32 {
    if ratio == 0.0 {
        return 0.0;
    }
    // FILD keeps the integer exact; round the mantissa product once, then rescale exactly.
    let bits = ratio.to_bits();
    let significand = (bits & 0x007f_ffff) | 0x0080_0000;
    let exponent = ((bits >> 23) & 0xff) as i32 - 150;
    let product = u64::from(count) * u64::from(significand);
    (f64::from(product as f32) * 2.0_f64.powi(exponent)) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apply_control_node_delta;
    use crate::tests::{
        synthetic_control_device_table_with_providers, synthetic_node_provider_row,
    };
    use crate::{
        MissionControlDeviceTableStatus, MissionControlNodeInitialMeshState,
        MissionControlNodeMeshState,
    };

    #[test]
    fn chassis_depletion_reaches_descendants_and_preserves_the_other_leg() {
        let rows = [-1, 0, 1, 2, 0]
            .into_iter()
            .enumerate()
            .map(|(index, parent_index)| {
                let mut row = synthetic_node_provider_row(0, index, 1.0_f32.to_bits());
                row.current_flags = Some(0);
                row.initial_mesh_state = Some(MissionControlNodeInitialMeshState {
                    parent_index,
                    flags: 0,
                    stage_count: 1,
                });
                row.mesh_state = Some(MissionControlNodeMeshState {
                    type1_value_bits: 1.0_f32.to_bits(),
                    visible_stage: 0,
                });
                row
            })
            .collect();
        let mut table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(Vec::new()),
            MissionControlNodeProviderTableStatus::Available(rows),
        );

        apply_control_node_delta(&mut table, 1, -100.0).unwrap();
        assert!(!propagate_chassis_damage(&mut table, 1).unwrap());
        for (key, amount, stage) in [
            (0, 100.0_f32, 0),
            (1, 0.0, 1),
            (2, 0.0, 1),
            (3, 0.0, 1),
            (4, 100.0, 0),
        ] {
            let row = control_node_provider_row(&table, key).unwrap();
            assert_eq!(row.current_amount_bits, amount.to_bits(), "provider {key}");
            assert_eq!(row.current_stage, stage, "provider {key}");
        }
        assert_eq!(table.node_provider_amount_bits, Some(200.0_f32.to_bits()));
    }
}
