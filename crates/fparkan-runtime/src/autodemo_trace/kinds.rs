use super::{read::Tick, WALK_ENTRY};
use fparkan_assets::research_kind;
use fparkan_terrain::{atmosphere_kind, building_kind, camera_kind, landscape_kind};

pub(super) fn compare(
    tick: &Tick,
    terrain_base: u32,
    animesh_base: u32,
    misload_base: u32,
    rust: &[Option<u32>],
) -> Result<Option<String>, String> {
    let gog = gog_kinds(tick, terrain_base, animesh_base, misload_base);
    let index = tick.index;
    let fparkan: Result<Vec<u32>, _> = rust
        .iter()
        .enumerate()
        .map(|(position, class)| {
            class.map(|class| class & 0xf).ok_or_else(|| {
                format!(
                    "tick {index} {WALK_ENTRY}: unsupported kind comparison, FParkan position={position} has no class"
                )
            })
        })
        .collect();

    match (&gog, &fparkan) {
        (Ok(gog), Ok(fparkan)) => {
            eprintln!("tick {index} {WALK_ENTRY}: kinds GOG={gog:?} FParkan={fparkan:?}");
        }
        _ => eprintln!("tick {index} {WALK_ENTRY}: kinds GOG={gog:?} FParkan={fparkan:?}"),
    }

    let gog = gog?;
    let fparkan = fparkan?;
    Ok((0..gog.len().max(fparkan.len())).find_map(|position| {
        let native = gog.get(position);
        let rust = fparkan.get(position);
        (native != rust).then(|| {
            format!(
                "tick {index} {WALK_ENTRY}: kind difference at position={position}, GOG={native:?} FParkan={rust:?}"
            )
        })
    }))
}

fn gog_kinds(
    tick: &Tick,
    terrain_base: u32,
    animesh_base: u32,
    misload_base: u32,
) -> Result<Vec<u32>, String> {
    let classes = [
        // Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
        // Entries at vtable + 0x2c, in order: 0x13520, 0x41e00, 0x33ae0, 0x4fb10.
        (terrain_base.checked_add(0x64474), Some(landscape_kind())),
        (terrain_base.checked_add(0x65a08), Some(atmosphere_kind())),
        (terrain_base.checked_add(0x6551c), Some(building_kind())),
        (terrain_base.checked_add(0x66558), Some(camera_kind())),
        // MisLoad.dll SHA-256 c607762bb67db14ca530927c8e1347339b62b0a163ac90c708ee83142292e2bf.
        // Entry at vtable + 0x2c: 0x2810.
        (misload_base.checked_add(0xe130), Some(research_kind())),
        // AniMesh.dll SHA-256 65659bf67f20e5be77d67a5b2f59968f61b94293143807fa59ca451c560c4f7e.
        // Entry 0x2fd0 at vtable + 0x2c reads the unrecorded instance field at +0x6d8.
        (animesh_base.checked_add(0x201d4), None),
    ];

    let mut kinds = Vec::new();
    for (group, slots) in tick.groups.iter().enumerate() {
        for (slot_index, slot) in slots.iter().enumerate() {
            if slot.pointer == 0 {
                continue;
            }
            // World3D.dll RVA 0x55f0 packs the low four bits of the class into the ID.
            let packed = (slot.id >> 24) & 0xf;
            let class = classes
                .iter()
                .find(|(address, _)| *address == Some(slot.vtable));
            let location = || {
                format!(
                    "tick {} {WALK_ENTRY}: GOG group={group} slot={slot_index} vtable={:08x} packed_id={:08x}",
                    tick.index, slot.vtable, slot.id
                )
            };
            match class {
                Some((_, Some(class))) if *class != packed => {
                    return Err(format!(
                        "{} class={class} differs from packed kind={packed}",
                        location()
                    ));
                }
                Some((_, class)) => kinds.push(class.unwrap_or(packed)),
                None => return Err(format!("{} unsupported kind comparison", location())),
            }
        }
    }
    Ok(kinds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autodemo_trace::read::Slot;

    const TERRAIN: u32 = 0x0272_0000;
    const ANIMESH: u32 = 0x027d_0000;
    const MISLOAD: u32 = 0x00f8_0000;

    fn tick(index: u32) -> Tick {
        Tick {
            index,
            sample: 0,
            frame: index,
            clock: [0; 10],
            input: Default::default(),
            rng: [0; 2],
            ai_rng: None,
            spawns: None,
            groups: std::array::from_fn(|_| Vec::new()),
        }
    }

    fn slot(id: u32, flags: u32, pointer: u32, vtable: u32) -> Slot {
        Slot {
            id,
            flags,
            pointer,
            vtable,
        }
    }

    #[test]
    fn recorded_autodemo_kinds() {
        // The first 14 slots in group zero are unchanged on ticks 1, 3 and 11.
        // Tick 3 added slots 14 and 15. Tick 11 added slot 16.
        let slots = [
            (0x1100_0000, 1, 0x1985_0a5c, 0x0278_4474),
            (0x1b00_0001, 1, 0x0376_36b0, 0x00f8_e130),
            (0x1b00_0002, 1, 0x0376_3330, 0x00f8_e130),
            (0x1700_0003, 1, 0x197b_dff0, 0x0278_5a08),
            (0x1300_0004, 1, 0x0bde_4ca0, 0x0278_551c),
            (0x1300_0005, 1, 0x0bde_5420, 0x0278_551c),
            (0x1300_0006, 1, 0x0bde_6f10, 0x0278_551c),
            (0x1300_0007, 1, 0x0bde_8778, 0x0278_551c),
            (0x1400_0008, 1, 0x0dbd_7eb0, 0x027f_01d4),
            (0x1400_0009, 1, 0x0dbd_be98, 0x027f_01d4),
            (0x1400_000a, 1, 0x0dbe_a540, 0x027f_01d4),
            (0x1400_000b, 1, 0x0dbe_b220, 0x027f_01d4),
            (0x1500_000c, 0, 0x0bde_c30c, 0x0278_6558),
            (0x1500_000d, 0, 0x0bde_b91c, 0x0278_6558),
            (0x1400_000e, 1, 0x0dbd_fec8, 0x027f_01d4),
            (0x1400_000f, 1, 0x0dbe_0e80, 0x027f_01d4),
            (0x1900_0010, 0, 0x0dbe_1b28, 0x027f_01d4),
        ];
        let classes = [1, 11, 11, 7, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 4, 4, 9].map(Some);
        for (index, count) in [(1, 14), (3, 16), (11, 17)] {
            let mut tick = tick(index);
            tick.groups[0] = slots[..count]
                .iter()
                .map(|&(id, flags, pointer, vtable)| slot(id, flags, pointer, vtable))
                .collect();
            assert_eq!(
                compare(&tick, TERRAIN, ANIMESH, MISLOAD, &classes[..count]),
                Ok(None)
            );
        }
    }

    #[test]
    fn compares_live_slots_across_groups_and_masks_rust_classes() {
        let mut tick = tick(7);
        tick.groups[0].push(slot(0x1f00_0000, 1, 0, 0xffff_ffff));
        tick.groups[0].push(slot(0x1100_0001, 0, 1, 0x0278_4474));
        tick.groups[5].push(slot(0x1405_0000, 0, 1, 0x027f_01d4));
        tick.groups[7].push(slot(0x1907_0000, 0, 1, 0x027f_01d4));
        assert_eq!(
            compare(
                &tick,
                TERRAIN,
                ANIMESH,
                MISLOAD,
                &[Some(0x11), Some(0x24), Some(0x39)]
            ),
            Ok(None)
        );
        for (rust, detail) in [
            (
                &[Some(1), Some(8), Some(5)][..],
                "position=1, GOG=Some(4) FParkan=Some(8)",
            ),
            (&[Some(1), Some(4)], "position=2, GOG=Some(9) FParkan=None"),
            (
                &[Some(1), Some(4), Some(9), Some(5)],
                "position=3, GOG=None FParkan=Some(5)",
            ),
        ] {
            let difference = compare(&tick, TERRAIN, ANIMESH, MISLOAD, rust)
                .unwrap()
                .unwrap();
            assert!(difference.starts_with("tick 7 World3D.dll RVA 0x6c49"));
            assert!(difference.contains(detail), "{difference}");
        }
        let error = compare(&tick, TERRAIN, ANIMESH, MISLOAD, &[Some(8), None]).unwrap_err();
        assert!(
            error.contains("unsupported kind comparison, FParkan position=1"),
            "{error}"
        );
    }

    #[test]
    fn rejects_inconsistent_encoding_and_unknown_vtables() {
        let mut tick = tick(3);
        tick.groups[4].push(slot(0x1704_0000, 0, 1, 0x0278_4474));
        let error = compare(&tick, TERRAIN, ANIMESH, MISLOAD, &[Some(7)]).unwrap_err();
        assert!(error.contains(
            "tick 3 World3D.dll RVA 0x6c49: GOG group=4 slot=0 vtable=02784474 packed_id=17040000 class=1 differs from packed kind=7"
        ), "{error}");

        tick.groups[4][0].vtable = 0x0278_4475;
        let error = compare(&tick, TERRAIN, ANIMESH, MISLOAD, &[Some(7)]).unwrap_err();
        assert!(
            error.contains(
                "GOG group=4 slot=0 vtable=02784475 packed_id=17040000 unsupported kind comparison"
            ),
            "{error}"
        );
    }

    #[test]
    fn does_not_recognize_a_wrapped_vtable_address() {
        let mut tick = tick(1);
        tick.groups[0].push(slot(0x1100_0000, 1, 1, 0x0006_4473));
        let error = compare(&tick, u32::MAX, ANIMESH, MISLOAD, &[Some(1)]).unwrap_err();
        assert!(
            error.contains("vtable=00064473 packed_id=11000000 unsupported"),
            "{error}"
        );
        tick.groups[0][0] = slot(0x1b00_0000, 1, 1, 0x00f8_e130);
        assert_eq!(
            compare(&tick, u32::MAX, ANIMESH, MISLOAD, &[Some(11)]),
            Ok(None)
        );
    }
}
