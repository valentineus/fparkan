use super::EffectRow;

/// Calls to the effect manager's virtual slots used by these group rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectManagerCommand {
    Slot18,
    Slot2c(u32),
    Slot30,
    Slot3c,
    Slot40,
}

pub(super) fn manager_command(
    kind: u32,
    group: u32,
    row: &EffectRow,
) -> Option<(EffectManagerCommand, u32)> {
    let command = match kind {
        8 => EffectManagerCommand::Slot18,
        10 => EffectManagerCommand::Slot2c(row[5]),
        11 => EffectManagerCommand::Slot30,
        18 => EffectManagerCommand::Slot3c,
        19 => EffectManagerCommand::Slot40,
        _ => return None,
    };
    Some((command, group.wrapping_shl(16).wrapping_add(row[4])))
}
