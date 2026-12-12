use super::{read::Tick, WALK_ENTRY};
use fparkan_world::ObjectHandle;
use std::collections::HashSet;

pub(super) fn compare_changes(
    before: &Tick,
    after: &Tick,
    previous: &[ObjectHandle],
    current: &[ObjectHandle],
) -> Option<String> {
    let gog_added = added_slots(before, after);
    let gog_removed = added_slots(after, before);
    let rust_added = added_handles(previous, current);
    let rust_removed = added_handles(current, previous);
    let gog_counts = [gog_added.len(), gog_removed.len()];
    let rust_counts = [rust_added.len(), rust_removed.len()];
    if gog_counts == [0; 2] && rust_counts == [0; 2] {
        return None;
    }

    let report = format!(
        "tick {} {WALK_ENTRY}: registry changes GOG added=[{}] removed=[{}] FParkan added={rust_added:?} removed={rust_removed:?}",
        after.index,
        gog_added.join(", "),
        gog_removed.join(", "),
    );
    eprintln!("{report}");
    (gog_counts != rust_counts).then_some(report)
}

fn added_slots(before: &Tick, after: &Tick) -> Vec<String> {
    let mut added = Vec::new();
    for (group, (old, new)) in before.groups.iter().zip(&after.groups).enumerate() {
        for (index, slot) in new.iter().enumerate() {
            if slot.pointer != 0
                && !old
                    .get(index)
                    .is_some_and(|old| (old.id, old.pointer) == (slot.id, slot.pointer))
            {
                added.push(format!(
                    "group={group} slot={index} packed_id={:08x} pointer={:08x}",
                    slot.id, slot.pointer,
                ));
            }
        }
    }
    added
}

fn added_handles(before: &[ObjectHandle], after: &[ObjectHandle]) -> Vec<ObjectHandle> {
    let before: HashSet<_> = before.iter().copied().collect();
    after
        .iter()
        .copied()
        .filter(|handle| !before.contains(handle))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autodemo_trace::read::Slot;

    fn tick(index: u32, group_zero: &[(u32, u32, u32)]) -> Tick {
        let mut groups = std::array::from_fn(|_| Vec::new());
        groups[0] = group_zero
            .iter()
            .map(|&(id, pointer, flags)| slot(id, pointer, flags))
            .collect();
        Tick {
            index,
            sample: 0,
            frame: index,
            clock: [0; 10],
            input: Default::default(),
            rng: [0; 2],
            ai_rng: None,
            spawns: None,
            groups,
        }
    }

    fn slot(id: u32, pointer: u32, flags: u32) -> Slot {
        Slot {
            id,
            pointer,
            flags,
            vtable: u32::from(pointer != 0),
        }
    }

    fn handle(slot: u32, generation: u32) -> ObjectHandle {
        ObjectHandle { slot, generation }
    }

    #[test]
    fn recorded_autodemo_additions() {
        // World3D.dll (GOG), SHA-256 17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e.
        let mut slots = [(0, 0, 0); 17];
        slots[14..].copy_from_slice(&[
            (0x1400_000e, 0x0dbd_fec8, 1),
            (0x1400_000f, 0x0dbe_0e80, 1),
            (0x1900_0010, 0x0dbe_1b28, 0),
        ]);
        let handles: [_; 10] = std::array::from_fn(|index| handle(index as u32, 1));
        for (index, old_len, new_len, added) in [
            (
                3,
                14,
                16,
                concat!(
                    "group=0 slot=14 packed_id=1400000e pointer=0dbdfec8, ",
                    "group=0 slot=15 packed_id=1400000f pointer=0dbe0e80"
                ),
            ),
            (
                11,
                16,
                17,
                "group=0 slot=16 packed_id=19000010 pointer=0dbe1b28",
            ),
        ] {
            let before = tick(index - 1, &slots[..old_len]);
            let after = tick(index, &slots[..new_len]);
            assert_eq!(
                compare_changes(&before, &after, &handles, &handles).unwrap(),
                format!("tick {index} World3D.dll RVA 0x6c49: registry changes GOG added=[{added}] removed=[] FParkan added=[] removed=[]")
            );
        }
    }

    #[test]
    fn changes_use_live_pairs_and_handle_generations() {
        let before = tick(1, &[(1, 0, 0), (2, 0x20, 0), (3, 0x30, 1), (4, 0x40, 0)]);
        let mut after = tick(2, &[(5, 0, 1), (2, 0x21, 0), (3, 0x30, 0)]);
        after.groups[7].push(slot(0, 0x50, 0));
        let result = compare_changes(&before, &after, &[], &[]).unwrap();
        assert!(result.contains(concat!(
            "GOG added=[group=0 slot=1 packed_id=00000002 pointer=00000021, ",
            "group=7 slot=0 packed_id=00000000 pointer=00000050] ",
            "removed=[group=0 slot=1 packed_id=00000002 pointer=00000020, ",
            "group=0 slot=3 packed_id=00000004 pointer=00000040]"
        )));

        let previous = [handle(9, 1), handle(2, 1), handle(7, 1)];
        let current = [handle(7, 1), handle(9, 2), handle(4, 1)];
        assert_eq!(
            added_handles(&previous, &current),
            [handle(9, 2), handle(4, 1)]
        );
        assert_eq!(
            added_handles(&current, &previous),
            [handle(9, 1), handle(2, 1)]
        );
        assert_eq!(compare_changes(&before, &after, &previous, &current), None);
        assert!(compare_changes(&before, &after, &previous, &current[1..]).is_some());

        after.groups[0][1] = slot(6, 0x20, 0);
        assert!(added_slots(&before, &after)[0].contains("packed_id=00000006 pointer=00000020"));
        assert!(added_slots(&after, &before)[0].contains("packed_id=00000002 pointer=00000020"));
    }
}
