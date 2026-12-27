//! Amount updates and distribution for Control node providers.

use super::{
    checked_control_float, checked_control_product, checked_control_ratio, checked_control_sum,
    control_node_provider_row, propagate_control_node_stage_inner, ControlNodeDistributionMode,
    ControlNodeProviderPublication, ControlResourceAccessError, MissionControlDeviceTableState,
    MissionControlNodeProviderRow, MissionControlNodeProviderTableStatus,
};

mod native;
pub use native::{
    apply_node_delta_10f30, NodeAmountContext, NodeAmountField, NodeAmountOwnerField,
};

pub(super) fn apply_control_node_delta(
    table: &mut MissionControlDeviceTableState,
    key: u32,
    delta: f32,
) -> Result<Option<ControlNodeProviderPublication>, ControlResourceAccessError> {
    apply_control_node_delta_inner(table, key, delta, false)
}

fn apply_control_node_distribution_delta(
    table: &mut MissionControlDeviceTableState,
    key: u32,
    delta: f32,
) -> Result<Option<ControlNodeProviderPublication>, ControlResourceAccessError> {
    apply_control_node_delta_inner(table, key, delta, true)
}

/// Control.dll RVA 0x10f30, partial. Root depletion callbacks and the recursive
/// update at 0x11105 are missing.
fn apply_control_node_delta_inner(
    table: &mut MissionControlDeviceTableState,
    key: u32,
    delta: f32,
    accumulate_delta: bool,
) -> Result<Option<ControlNodeProviderPublication>, ControlResourceAccessError> {
    let rows = match &mut table.node_provider_status {
        MissionControlNodeProviderTableStatus::Available(rows) => rows,
        MissionControlNodeProviderTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::NodeProviderTableUnavailable(
                reason.clone(),
            ))
        }
    };
    let row_count = rows.len();
    let row = usize::try_from(key)
        .ok()
        .and_then(|index| rows.get_mut(index))
        .ok_or(ControlResourceAccessError::NodeProviderKeyOutOfRange { key, row_count })?;
    checked_control_float(0, "provider delta", delta)?;
    if delta == 0.0 {
        return Ok(None);
    }
    let previous = checked_control_float(
        0,
        "provider amount",
        f32::from_bits(row.current_amount_bits),
    )?;
    let maximum = checked_control_float(0, "provider maximum", row.source_row.max_volume)?;
    if maximum < 0.0 || previous < 0.0 || previous > maximum {
        return Err(ControlResourceAccessError::InvalidNodeProviderAmount { key });
    }
    let amount =
        checked_control_sum(0, "provider amount plus delta", previous, delta)?.clamp(0.0, maximum);
    if amount == previous {
        row.current_amount_bits = amount.to_bits();
        return Ok(None);
    }
    let flags = row
        .current_flags
        .ok_or(ControlResourceAccessError::UnsupportedField {
            factory_tag: 0,
            field: "provider flags",
        })?;
    let depletion = amount == 0.0 && (key == 0 || flags & 1 != 0);
    // Control+0x11085 marks class 3 without the mobile death callbacks or root cascade.
    if depletion
        && !table.node_provider_depletion_marked
        && !table
            .native_control_class
            .is_some_and(|class| class.class_id == 3)
    {
        return Err(ControlResourceAccessError::UnsupportedNodeLifecycle { key });
    }
    let total_bits =
        table
            .node_provider_amount_bits
            .ok_or(ControlResourceAccessError::UnsupportedField {
                factory_tag: 0,
                field: "provider aggregate",
            })?;
    let total = checked_control_float(0, "provider aggregate", f32::from_bits(total_bits))?;
    if total < 0.0 {
        return Err(ControlResourceAccessError::InvalidNodeProviderAmount { key });
    }
    let change = checked_control_sum(0, "provider amount change", amount, -previous)?;
    let total = checked_control_sum(0, "provider aggregate", total, change)?.max(0.0);
    let ratio = checked_control_ratio("provider ratio", amount, maximum)?;
    let accumulated_delta = if accumulate_delta {
        let previous = checked_control_float(
            0,
            "provider accumulated delta",
            f32::from_bits(row.current_accumulated_delta_bits),
        )?;
        Some(checked_control_sum(
            0,
            "provider accumulated delta",
            change,
            previous,
        )?)
    } else {
        None
    };
    let mesh = row
        .mesh_state
        .as_mut()
        .ok_or(ControlResourceAccessError::UnsupportedField {
            factory_tag: 0,
            field: "model node state",
        })?;
    row.current_amount_bits = amount.to_bits();
    if let Some(accumulated_delta) = accumulated_delta {
        row.current_accumulated_delta_bits = accumulated_delta.to_bits();
    }
    row.current_type1_value_bits = ratio.to_bits();
    mesh.type1_value_bits = ratio.to_bits();
    row.current_flags = Some(if amount == 0.0 {
        flags | 0x10
    } else {
        flags & !0x10
    });
    table.node_provider_amount_bits = Some(total.to_bits());
    table.node_provider_dirty = true;
    table.node_provider_depletion_marked |= depletion;
    Ok(Some(ControlNodeProviderPublication {
        key,
        type1_value_bits: ratio.to_bits(),
    }))
}

fn checked_control_node_provider_amounts(
    row: &MissionControlNodeProviderRow,
    key: u32,
) -> Result<(f32, f32), ControlResourceAccessError> {
    let amount = checked_control_float(
        0,
        "provider amount",
        f32::from_bits(row.current_amount_bits),
    )?;
    let maximum = checked_control_float(0, "provider maximum", row.source_row.max_volume)?;
    if amount < 0.0 || maximum < amount {
        return Err(ControlResourceAccessError::InvalidNodeProviderAmount { key });
    }
    Ok((amount, maximum))
}

pub(super) fn distribute_control_node_amount(
    table: &mut MissionControlDeviceTableState,
    delta: f32,
    mode: ControlNodeDistributionMode,
    revive_exhausted: bool,
) -> Result<(), ControlResourceAccessError> {
    if table.node_provider_distribution_suspended || delta == 0.0 {
        return Ok(());
    }
    let delta = checked_control_float(0, "provider distribution delta", delta)?;
    let mut updated = table.clone();
    distribute_control_node_amount_inner(&mut updated, delta, mode, revive_exhausted)?;
    *table = updated;
    Ok(())
}

/// Control.dll RVA 0x10ba0, partial. Distribution is split into the row pass
/// below and the final traversal from node zero.
pub(super) fn distribute_control_node_amount_inner(
    table: &mut MissionControlDeviceTableState,
    delta: f32,
    mode: ControlNodeDistributionMode,
    revive_exhausted: bool,
) -> Result<(), ControlResourceAccessError> {
    if distribute_control_node_amount_rows(table, delta, mode, revive_exhausted)? {
        // Native 0x10ba0 finishes with 0x11130(root, update_effects=true).
        propagate_control_node_stage_inner(table, 0, true)?;
    }
    Ok(())
}

pub(super) fn distribute_control_node_amount_rows(
    table: &mut MissionControlDeviceTableState,
    delta: f32,
    mode: ControlNodeDistributionMode,
    revive_exhausted: bool,
) -> Result<bool, ControlResourceAccessError> {
    let row_count = match &table.node_provider_status {
        MissionControlNodeProviderTableStatus::Available(rows) => rows.len(),
        MissionControlNodeProviderTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::NodeProviderTableUnavailable(
                reason.clone(),
            ));
        }
    };
    let aggregate_bits =
        table
            .node_provider_amount_bits
            .ok_or(ControlResourceAccessError::UnsupportedField {
                factory_tag: 0,
                field: "provider aggregate",
            })?;
    let aggregate = checked_control_float(0, "provider aggregate", f32::from_bits(aggregate_bits))?;
    if aggregate < 0.0 {
        return Err(ControlResourceAccessError::InvalidNodeProviderAmount { key: 0 });
    }

    let capacity = if delta > 0.0 {
        if revive_exhausted {
            let maximum_bits = table.node_provider_maximum_amount_bits.ok_or(
                ControlResourceAccessError::UnsupportedField {
                    factory_tag: 0,
                    field: "provider maximum aggregate",
                },
            )?;
            let maximum = checked_control_float(
                0,
                "provider maximum aggregate",
                f32::from_bits(maximum_bits),
            )?;
            checked_control_sum(0, "provider remaining total capacity", maximum, -aggregate)?
        } else {
            let rows = match &table.node_provider_status {
                MissionControlNodeProviderTableStatus::Available(rows) => rows,
                MissionControlNodeProviderTableStatus::Unavailable(reason) => {
                    return Err(ControlResourceAccessError::NodeProviderTableUnavailable(
                        reason.clone(),
                    ));
                }
            };
            let mut capacity = 0.0_f32;
            for (index, row) in rows.iter().enumerate() {
                let key = u32::try_from(index).map_err(|_| {
                    ControlResourceAccessError::NodeProviderKeyOutOfRange {
                        key: u32::MAX,
                        row_count,
                    }
                })?;
                let flags =
                    row.current_flags
                        .ok_or(ControlResourceAccessError::UnsupportedField {
                            factory_tag: 0,
                            field: "provider flags",
                        })?;
                if flags & 0x10 != 0 {
                    continue;
                }
                let (amount, maximum) = checked_control_node_provider_amounts(row, key)?;
                let free = checked_control_sum(0, "provider free capacity", maximum, -amount)?;
                capacity = checked_control_sum(0, "provider total free capacity", capacity, free)?;
            }
            capacity
        }
    } else {
        -aggregate
    };
    if capacity == 0.0 {
        return Ok(false);
    }

    let bounded_delta = if delta > 0.0 {
        if delta > capacity {
            capacity
        } else {
            delta
        }
    } else if delta < capacity {
        capacity
    } else {
        delta
    };

    match mode {
        ControlNodeDistributionMode::Proportional => {
            let adjusted_aggregate = checked_control_sum(
                0,
                "provider aggregate after distribution",
                aggregate,
                bounded_delta,
            )?;
            let applied_delta = checked_control_sum(
                0,
                "provider applied distribution delta",
                adjusted_aggregate,
                -aggregate,
            )?;
            let ratio =
                checked_control_ratio("provider distribution ratio", applied_delta, capacity)?;
            for index in 0..row_count {
                let key = u32::try_from(index).map_err(|_| {
                    ControlResourceAccessError::NodeProviderKeyOutOfRange {
                        key: u32::MAX,
                        row_count,
                    }
                })?;
                if delta > 0.0 && !revive_exhausted {
                    let flags = control_node_provider_row(table, key)?.current_flags.ok_or(
                        ControlResourceAccessError::UnsupportedField {
                            factory_tag: 0,
                            field: "provider flags",
                        },
                    )?;
                    if flags & 0x10 != 0 {
                        continue;
                    }
                }
                let (amount, maximum) = checked_control_node_provider_amounts(
                    control_node_provider_row(table, key)?,
                    key,
                )?;
                let row_delta = if delta > 0.0 {
                    let free = checked_control_sum(0, "provider free capacity", maximum, -amount)?;
                    checked_control_product(0, "provider proportional addition", free, ratio)?
                } else {
                    -checked_control_product(0, "provider proportional withdrawal", ratio, amount)?
                };
                apply_control_node_distribution_delta(table, key, row_delta)?;
            }
        }
        ControlNodeDistributionMode::Sequential => {
            let mut remaining = delta;
            if delta > 0.0 {
                for index in 0..row_count {
                    if remaining <= 0.0 {
                        break;
                    }
                    let key = u32::try_from(index).map_err(|_| {
                        ControlResourceAccessError::NodeProviderKeyOutOfRange {
                            key: u32::MAX,
                            row_count,
                        }
                    })?;
                    if !revive_exhausted {
                        let flags = control_node_provider_row(table, key)?.current_flags.ok_or(
                            ControlResourceAccessError::UnsupportedField {
                                factory_tag: 0,
                                field: "provider flags",
                            },
                        )?;
                        if flags & 0x10 != 0 {
                            continue;
                        }
                    }
                    let (amount, maximum) = checked_control_node_provider_amounts(
                        control_node_provider_row(table, key)?,
                        key,
                    )?;
                    let free = checked_control_sum(0, "provider free capacity", maximum, -amount)?;
                    let row_delta = if remaining <= free { remaining } else { free };
                    if row_delta != 0.0 {
                        apply_control_node_distribution_delta(table, key, row_delta)?;
                        remaining = checked_control_sum(
                            0,
                            "provider remaining addition",
                            remaining,
                            -row_delta,
                        )?;
                    }
                }
            } else {
                for index in (0..row_count).rev() {
                    if remaining >= 0.0 {
                        break;
                    }
                    let key = u32::try_from(index).map_err(|_| {
                        ControlResourceAccessError::NodeProviderKeyOutOfRange {
                            key: u32::MAX,
                            row_count,
                        }
                    })?;
                    let (amount, _) = checked_control_node_provider_amounts(
                        control_node_provider_row(table, key)?,
                        key,
                    )?;
                    let requested = -remaining;
                    let removed = if amount < requested {
                        amount
                    } else {
                        requested
                    };
                    if removed != 0.0 {
                        let row_delta = -removed;
                        apply_control_node_distribution_delta(table, key, row_delta)?;
                        remaining = checked_control_sum(
                            0,
                            "provider remaining withdrawal",
                            removed,
                            remaining,
                        )?;
                    }
                }
            }
        }
    }

    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        tests::{synthetic_control_device_table_with_providers, synthetic_node_provider_row},
        MissionControlClassProjection, MissionControlClassSource, MissionControlDeviceTableStatus,
    };

    fn table() -> MissionControlDeviceTableState {
        let mut root = synthetic_node_provider_row(0, 0, 1.0_f32.to_bits());
        root.current_flags = Some(0);
        let mut child = synthetic_node_provider_row(0, 1, 1.0_f32.to_bits());
        child.source_row.max_volume = 40.0;
        child.initial_amount_bits = 40.0_f32.to_bits();
        child.current_amount_bits = 40.0_f32.to_bits();
        child.processed_amount_bits = 40.0_f32.to_bits();
        child.current_flags = Some(1);
        for row in [&mut root, &mut child] {
            row.mesh_state = Some(crate::MissionControlNodeMeshState {
                type1_value_bits: 1.0_f32.to_bits(),
                visible_stage: 0,
            });
        }
        let mut table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(Vec::new()),
            MissionControlNodeProviderTableStatus::Available(vec![root, child]),
        );
        table.native_control_class = Some(MissionControlClassProjection {
            class_id: 3,
            source: MissionControlClassSource::UnitDatHighBit {
                header_flags: 0x8000_0010,
            },
        });
        table
    }

    #[test]
    fn static_depletion_matches_native_root_and_critical_child_without_cascading() {
        for (key, delta, root, child, total) in [
            (0, -150.0, 0, 0x4220_0000, 0x4220_0000),
            (1, -60.0, 0x42c8_0000, 0, 0x42c8_0000),
        ] {
            let mut table = table();
            let publication = apply_control_node_delta(&mut table, key, delta)
                .unwrap()
                .unwrap();
            assert_eq!(publication.type1_value_bits, 0);
            assert_eq!(table.node_provider_amount_bits, Some(total));
            assert!(table.node_provider_depletion_marked);
            let MissionControlNodeProviderTableStatus::Available(rows) =
                &table.node_provider_status
            else {
                panic!()
            };
            assert_eq!(rows[0].current_amount_bits, root);
            assert_eq!(rows[1].current_amount_bits, child);
            assert_ne!(rows[key as usize].current_flags.unwrap() & 0x10, 0);
            apply_control_node_delta(&mut table, key, 10.0).unwrap();
            assert!(
                table.node_provider_depletion_marked,
                "native marker survives repair"
            );
        }
    }

    #[test]
    fn mobile_death_callbacks_remain_explicit_until_the_marker_is_already_set() {
        let mut table = table();
        table.native_control_class = Some(MissionControlClassProjection {
            class_id: 4,
            source: MissionControlClassSource::RootPrototypeFourCc {
                source_type: crate::CONTROL_CLASS_SOURCE_BTLU,
            },
        });
        let before = table.clone();
        assert_eq!(
            apply_control_node_delta(&mut table, 0, -150.0),
            Err(ControlResourceAccessError::UnsupportedNodeLifecycle { key: 0 })
        );
        assert_eq!(table, before);
        table.node_provider_depletion_marked = true;
        apply_control_node_delta(&mut table, 0, -150.0).unwrap();
        assert_eq!(table.node_provider_amount_bits, Some(0x4220_0000));
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_scripted_raid_depletes_the_stock_bunker_root() {
        use crate::*;
        use fparkan_vfs::DirectoryVfs;
        use std::sync::Arc;
        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
        let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
        load_gameplay_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/CAMPAIGN/CAMPAIGN.04/Mission.02/data.tma".into(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
            None,
        )
        .unwrap();
        let report = simulate_mission_report(&mut engine, 900_000).unwrap();
        let table = &loaded_mission_control_device_tables(&engine).unwrap()[0];
        assert!(table.node_provider_depletion_marked);
        let row = crate::control_node_provider_row(table, 0).unwrap();
        assert_eq!(row.current_amount_bits, 0);
        assert_eq!(row.mesh_state.unwrap().type1_value_bits, 0);
        assert_ne!(row.current_flags.unwrap() & 0x10, 0);
        assert!(
            fparkan_world::transform_state(&engine.world, table.handle).is_ok(),
            "static depletion does not immediately delete the building"
        );
        assert!(!report
            .combat
            .unavailable
            .keys()
            .any(|(_, reason)| *reason == "damage_error"));
    }
}
