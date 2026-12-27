use super::*;
use crate::ffi::dx7_tests::{
    prepare_shade_fixture, release_terrain_shade_for_test, shade_test_parts, started_textures,
};
use crate::ffi::terrain_buffers::shade::{construct_shade_278e0, get_shade_27720};
use fparkan_x87::terrain::world::{set_world_scalar_17ad0, world_scalar_address_17ac0};

// Control +0x15887 obtains the pointer through World +0x10, then reads
// the pointed-to word. The temporary output belongs to the caller's stack.
fn control_scalar_15887(ngi: &mut Ngi, world: u32) -> &u32 {
    const OUTPUT: u32 = 0x5ffd_0000;
    assert_ne!(world, 0);
    let table = ngi.heap.word(world, 0x15887);
    assert_eq!(table, WORLD_TABLE);
    assert_eq!(ngi.heap.word(table + 0x10, 0x15887), TERRAIN + 0x17ac0);
    assert!((0..4).all(|i| !ngi.heap.mapped(OUTPUT + i)));
    ngi.heap.blocks.insert(OUTPUT, vec![0]);
    let result = world_scalar_address_17ac0(&mut ngi.heap, world, OUTPUT);
    let address = ngi.heap.word(OUTPUT, 0x1588a);
    ngi.heap.blocks.remove(&OUTPUT).unwrap();
    assert_eq!(result, address);
    assert_eq!(address, world + 0xc);
    &ngi.heap.blocks[&world][((address - world) / 4) as usize]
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
        control_scalar_15887(ngi, world),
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
        let scalar = control_scalar_15887(ngi, world);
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
