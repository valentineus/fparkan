use crate::production::ResearchTable;
use fparkan_prototype::{UnitComponentRecord, UnitComponentTreeNode};
use fparkan_x87::fadd32;

pub mod aim_target;
pub mod manual_policy;

/// iron3d.dll RVA 0x56f50. The caller supplies both running totals.
pub(crate) fn component_cost(
    records: &[UnitComponentRecord],
    tree: &[UnitComponentTreeNode],
    index: usize,
    table: Option<&ResearchTable<'_>>,
    ore: &mut f32,
    power: &mut f32,
) -> bool {
    let Some(table) = table else {
        return false;
    };
    let part = &records[index];
    if part.kind == 0 {
        return true;
    }
    let row = (table.find)(&part.resource_raw);
    let mut valid = false;
    if row >= 0 {
        if let Some(words) = (table.read)(row) {
            *ore = fadd32(f32::from_bits(words[6]), *ore);
            *power = fadd32(f32::from_bits(words[5]), *power);
            valid = words[0] != 0 && words[2] != 0;
        }
    }
    let count = part.immediate_child_count;
    if count as i32 > 0 {
        let mut i = 0;
        loop {
            let child = if i < count {
                tree[index].children[i as usize]
            } else {
                unreachable!("iron3d.dll RVA 0x56fe5: null child");
            };
            if !component_cost(records, tree, child, Some(table), ore, power) {
                valid = false;
            }
            i += 1;
            if i >= part.immediate_child_count {
                break;
            }
        }
    }
    valid
}
