use super::*;
use crate::ffi::dx7_tests::{
    prepare_shade_fixture, release_terrain_shade_for_test, shade_test_parts, started_textures,
};
use crate::ffi::terrain_buffers::shade::{construct_shade_278e0, get_shade_27720};
use fparkan_x87::terrain::world::{set_world_scalar_17ad0, world_scalar_address_17ac0};

mod gravity;

// Control +0x15887 and +0x27df2 read the pointer from their local output.
// The borrow cannot outlive the owning Ngi or overlap world release.
pub(super) fn control_world_scalar(
    ngi: &mut Ngi,
    world: u32,
    call_rva: u32,
    output_rva: u32,
) -> Option<&u32> {
    control_world_scalar_with(ngi, world, call_rva, output_rva, world_scalar_address_17ac0)
}

fn control_world_scalar_with(
    ngi: &mut Ngi,
    world: u32,
    call_rva: u32,
    output_rva: u32,
    get_address: impl FnOnce(&mut Heap, u32, u32) -> u32,
) -> Option<&u32> {
    const OUTPUT: u32 = 0x5ffd_0000;
    // Control retains its own World pointer at +0x44. It may have a
    // different lifetime from the World3D reference in Ngi.
    if world == 0 || !ngi.heap.blocks.contains_key(&world) {
        return None;
    }
    let table = ngi.heap.word(world, call_rva);
    if table != WORLD_TABLE {
        return None;
    }
    assert_eq!(ngi.heap.word(table + 0x10, call_rva), TERRAIN + 0x17ac0);
    assert!((0..4).all(|i| !ngi.heap.mapped(OUTPUT + i)));
    ngi.heap.blocks.insert(OUTPUT, vec![0]);
    // The native caller ignores EAX and dereferences the local output.
    let _eax = get_address(&mut ngi.heap, world, OUTPUT);
    let address = ngi.heap.word(OUTPUT, output_rva);
    ngi.heap.blocks.remove(&OUTPUT).unwrap();
    let (&base, words) = ngi.heap.blocks.range(..=address).next_back()?;
    let offset = address - base;
    assert_eq!(offset % 4, 0);
    words.get((offset / 4) as usize)
}

fn check_scalar_slots(ngi: &mut Ngi, world: u32) {
    const IO: u32 = 0x4f00_0000;
    assert_eq!(ngi.world_7951a4, world);
    assert_ne!(world, 0);
    let table = ngi.heap.word(world, 0x17ac0);
    assert_eq!(table, WORLD_TABLE);
    assert_eq!(ngi.heap.word(table + 0x10, 0x17ac0), TERRAIN + 0x17ac0);
    assert_eq!(ngi.heap.word(table + 0x14, 0x17ad0), TERRAIN + 0x17ad0);
    let scalar_address = &ngi.heap.blocks[&world][3] as *const u32;
    let before = ngi.heap.clone();
    assert!(std::ptr::eq(
        control_world_scalar(ngi, world, 0x15887, 0x1588a).unwrap(),
        scalar_address
    ));
    assert_eq!(ngi.heap, before);
    assert!(!ngi.heap.mapped(IO));
    ngi.heap.blocks.insert(IO, vec![0xa55a_c33c; 2]);

    let mut expected = ngi.heap.clone();
    for (index, byte) in (world + 0xc).to_le_bytes().into_iter().enumerate() {
        expected.set_byte(IO + 1 + index as u32, byte, 0);
    }
    assert_eq!(
        world_scalar_address_17ac0(&mut ngi.heap, world, IO + 1),
        world + 0xc
    );
    assert_eq!(ngi.heap, expected);

    for value in [0x8000_0000, 0x7fc0_1234, u32::MAX, 0] {
        for (index, byte) in value.to_le_bytes().into_iter().enumerate() {
            ngi.heap.set_byte(IO + 2 + index as u32, byte, 0);
        }
        let mut expected = ngi.heap.clone();
        expected.set_word(world + 0xc, value, 0);
        assert_eq!(set_world_scalar_17ad0(&mut ngi.heap, world, IO + 2), IO + 2);
        assert_eq!(ngi.heap, expected);
        let before = ngi.heap.clone();
        let scalar = control_world_scalar(ngi, world, 0x27df2, 0x27df5).unwrap();
        assert!(std::ptr::eq(scalar, scalar_address));
        assert_eq!(*scalar, value);
        assert_eq!(ngi.heap, before);
    }

    let mut expected = ngi.heap.clone();
    expected.set_word(world + 0xc, world + 0xc, 0);
    assert_eq!(
        world_scalar_address_17ac0(&mut ngi.heap, world, world + 0xc),
        world + 0xc
    );
    assert_eq!(
        set_world_scalar_17ad0(&mut ngi.heap, world, world + 0xc),
        world + 0xc
    );
    assert_eq!(ngi.heap, expected);
    ngi.heap.blocks.remove(&IO);
}

#[test]
fn cold_shade_and_world3d_share_the_world_until_world3d_close() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    prepare_shade_fixture(&mut ngi, &mut dx7);
    let queue = get_queue_5230(ngi.queue_count_7951d0, ngi.queue_7951f0);
    assert_ne!(queue, 0);
    assert!(!ngi.heap.mapped(WORLD_SLOT));
    assert_eq!(ngi.world_7951a4, 0);

    let mut loaded = false;
    let shade = get_shade_27720(
        &mut (&mut ngi, &mut dx7),
        shade_test_parts,
        |ctx, this, outer| {
            let before = [0xc98, 0xca0].map(|offset| ctx.0.heap.word(this + offset, 0));
            assert_eq!(before, [0xbaad_f00d; 2]);
            construct_shade_278e0(
                ctx,
                shade_test_parts,
                this,
                outer,
                Some(0xbaad_f00d),
                || {},
                |ctx, shade| {
                    let (ngi, _) = shade_test_parts(ctx);
                    let world = ngi.heap.word(shade + 0xca0, 0x27df0);
                    let shade_queue = ngi.heap.word(shade + 0xc98, 0x27df0);
                    assert_ne!(world, 0);
                    assert_eq!(shade_queue, queue);
                    assert_eq!(ngi.heap.word(WORLD_SLOT, 0x27df0), world);
                    assert_eq!(ngi.heap.word(WORLD_SLOT + 4, 0x27df0), 1);
                    assert_eq!(ngi.heap.word(world + 8, 0x27df0), queue);
                    assert_eq!(ngi.world_7951a4, 0);
                    println!(
                        "cold Terrain shade={shade:08x} +c98={:08x}->{shade_queue:08x} +ca0={:08x}->{world:08x}",
                        before[0], before[1]
                    );
                    loaded = true;
                    Ok(())
                },
                |_| Ok(()),
            )
        },
    )
    .unwrap();
    assert!(loaded && shade != 0);
    let world = ngi.heap.word(shade + 0xca0, 0x27dea);
    let storage = ngi.heap.word(world + 0x88, 0x16701);
    assert_ne!(storage, 0);
    let blocks_before = ngi.heap.blocks.len();
    ngi.acquire_terrain_world_14198(&mut dx7);
    assert_eq!(ngi.world_7951a4, world);
    assert_eq!(ngi.heap.blocks.len(), blocks_before);
    // Control +0x7830 stores GetWorld() at owner +0x44.
    let control_world = ngi.terrain_get_world_166a0(&mut dx7);
    assert_eq!(control_world, world);
    assert_eq!(ngi.heap.word(world + 0xc, 0), 0x4120_0000);
    check_scalar_slots(&mut ngi, control_world);

    release_terrain_shade_for_test(&mut ngi, &mut dx7, shade);
    assert!(ngi.heap.mapped(world) && ngi.heap.mapped(storage));
    let releases = dx7.release_log.len();
    ngi.close_terrain_world_144fa(&mut dx7);
    assert_eq!(
        dx7.release_log[releases..],
        [[2, storage, 0, 0], [2, world, 0, 0]]
    );
    assert_eq!(ngi.world_7951a4, 0);
    assert_eq!(ngi.heap.word(WORLD_SLOT, 0x167d0), world);
    assert_eq!(ngi.heap.word(WORLD_SLOT + 4, 0x167d0), 0);
    assert!(!ngi.heap.mapped(world) && !ngi.heap.mapped(storage));

    ngi.acquire_terrain_world_14198(&mut dx7);
    let next = ngi.world_7951a4;
    assert_ne!(next, 0);
    assert_ne!(next, world);
    assert_eq!(ngi.heap.word(WORLD_SLOT, 0x16739), next);
    assert_eq!(ngi.heap.word(WORLD_SLOT + 4, 0x1673e), 1);
    assert_eq!(ngi.heap.word(next + 8, 0x1672d), queue);
    assert_eq!(ngi.heap.word(next + 0xc, 0x16732), 0x4120_0000);
    let next_control_world = ngi.terrain_get_world_166a0(&mut dx7);
    assert_eq!(next_control_world, next);
    check_scalar_slots(&mut ngi, next_control_world);
    ngi.close_terrain_world_144fa(&mut dx7);
    ngi.close_world_queue_136b1(&mut dx7);
}

#[test]
fn renderer_failure_precedes_the_first_world_request() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    prepare_shade_fixture(&mut ngi, &mut dx7);
    let before = ngi.heap.clone();
    let calls = dx7.release_log.len();
    let mut allocated = 0;
    let blocks = std::array::from_fn::<_, 7, _>(|i| 0x3000_0000 + i as u32 * 0x10000);
    dx7.queue_news(blocks);
    ngi.drivers.renderer = 0;
    let result = get_shade_27720(
        &mut (&mut ngi, &mut dx7),
        shade_test_parts,
        |ctx, this, outer| {
            allocated = this;
            construct_shade_278e0(
                ctx,
                shade_test_parts,
                this,
                outer,
                Some(0xbaad_f00d),
                || {},
                |_, _| panic!("material load reached after renderer failure"),
                |_| Ok(()),
            )
        },
    );
    assert!(result.is_err());
    assert_eq!(allocated, blocks[0]);
    let expected: Vec<_> = blocks.into_iter().rev().map(|p| [2, p, 0, 0]).collect();
    assert_eq!(dx7.release_log[calls..], expected);
    assert_eq!(ngi.heap, before);
    assert!(!ngi.heap.mapped(WORLD_SLOT));
    assert_eq!(ngi.world_7951a4, 0);
    assert_eq!(ngi.terrain_buffers.shade_flag_72048, 0);
}

#[test]
fn empty_world_owner_does_not_release_the_terrain_singleton() {
    let (mut dx7, mut ngi) = started_textures();
    let releases = dx7.release_log.len();
    let before = ngi.heap.clone();
    ngi.close_terrain_world_144fa(&mut dx7);
    assert_eq!(ngi.heap, before);
    assert_eq!(dx7.release_log.len(), releases);
    assert!(!ngi.heap.mapped(WORLD_SLOT));

    // A failed first allocation leaves Terrain initialized with a null slot.
    // World3D's null owner skips the virtual release, so the flag remains set.
    map_terrain_world(&mut ngi.heap);
    ngi.heap.set_word(WORLD_SLOT + 4, 1, 0x1673e);
    ngi.acquire_terrain_world_14198(&mut dx7);
    assert_eq!(ngi.world_7951a4, 0);
    let failed = ngi.heap.clone();
    ngi.close_terrain_world_144fa(&mut dx7);
    assert_eq!(ngi.heap, failed);
    assert_eq!(ngi.heap.word(WORLD_SLOT + 4, 0x144fa), 1);
    assert_eq!(dx7.release_log.len(), releases);
}

#[test]
fn world_allocation_failures_follow_the_production_owner_path() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let queue = get_queue_5230(ngi.queue_count_7951d0, ngi.queue_7951f0);
    assert_ne!(queue, 0);

    dx7.queue_news([0]);
    let releases = dx7.release_log.len();
    ngi.acquire_terrain_world_14198(&mut dx7);
    assert_eq!(ngi.world_7951a4, 0);
    assert_eq!(ngi.heap.word(WORLD_SLOT, 0x16756), 0);
    assert_eq!(ngi.heap.word(WORLD_SLOT + 4, 0x1674c), 1);
    assert_eq!(ngi.terrain_get_world_166a0(&mut dx7), 0);
    ngi.close_terrain_world_144fa(&mut dx7);
    assert_eq!(dx7.release_log.len(), releases);
    assert_eq!(ngi.heap.word(WORLD_SLOT + 4, 0x1674c), 1);

    // The Terrain singleton can be released directly even when no World3D
    // owner was published. World3D's null-owner close above skips this call.
    release_world_167d0(&mut ngi.heap, 0, TERRAIN, 0, |_, _, _| {
        panic!("null release")
    });
    dx7.queue_news([0x3000_0000, 0]);
    ngi.acquire_terrain_world_14198(&mut dx7);
    let owner = ngi.world_7951a4;
    assert_eq!(owner, 0x3000_0000);
    assert_eq!(ngi.heap.word(owner + 0x88, 0x16701), 0);
    assert_eq!(ngi.heap.word(owner + 8, 0x1672d), queue);
    assert_eq!(ngi.terrain_get_world_166a0(&mut dx7), owner);
    dx7.queue_news([]);
    ngi.close_terrain_world_144fa(&mut dx7);
    assert_eq!(dx7.release_log[releases..], [[2, owner, 0, 0]]);
    assert!(!ngi.heap.mapped(owner));
    assert_eq!(ngi.heap.word(WORLD_SLOT + 4, 0x167d5), 0);
    ngi.close_world_queue_136b1(&mut dx7);
}
