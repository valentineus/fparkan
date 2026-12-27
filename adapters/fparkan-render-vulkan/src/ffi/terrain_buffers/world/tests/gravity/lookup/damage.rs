//! Control +12ce0 dispatches to the registered primary Agent scene and +ebc0.

use super::super::super::super::ray::collect_tests::{collect_world, register_fixture_scene};
use super::*;
use fparkan_msh::animesh_scene::{query::query_interface_1320, SceneStateWord};
use fparkan_x87::{
    control::{
        damage_ingress::{damage_ingress_ebc0, DamageIngressHost},
        detached::{
            impact::{detach_102a0, ImpactHost},
            impulse::DetachedArithmetic,
            queue::DetachedQueue,
        },
        owner_init::ControlInitImage,
        owner_query::query_owner_76f0,
        physical_refresh::{update_physical_12ce0, PhysicalOwnerCall, PhysicalRefreshHost},
        pose::physical_impact::{apply_physical_impact_10030, PhysicalImpactHost},
        shield_absorb::ShieldAbsorbHost,
    },
    ngi32::driver::{delete_block, Heap},
};
use std::num::NonZeroU32;

mod manual;

const TARGET: u32 = 0x5ffc_0000;
const SOURCE_SCENE: u32 = 0x5fe6_0000;
const RECORD: u32 = 0x5ffa_0000;
const TYPE: u32 = 0x5ff9_0000;
const LOCAL: u32 = 0x5ff6_0000;
const TARGET_ROW: u32 = 0x5ff5_0000;
const TARGET_DELTA: &str = "Control +0x10f30 live owner required";
const CONTROL_BASE: u32 = 0x1000_0000;
const MESH_BASE: u32 = 0x1000_0000;
const LAND: u32 = 0x5fee_0000;
const GRID: u32 = 0x5fed_0000;
const ROW: u32 = 0x5fec_0000;
const CHILDREN: u32 = 0x5feb_0000;
const MESH: u32 = 0x5fea_0004;
const COLLECT_SPHERE: u32 = 0x5fe9_0000;
const COLLECT_MASK: u32 = 0x5fe8_0000;
const COLLECT_OUTPUT: u32 = 0x5fe7_0000;
const PRIMARY_TABLE: u32 = CONTROL_BASE + 0x3d298;
const SECONDARY_TABLE: u32 = CONTROL_BASE + 0x3d254;

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Collect,
    Find(u32),
    Query(u32, u32),
    Ingress(u32, u32),
    Notify(u32, u32),
    Prepare(u32, u32),
    Dispatch(u32, u32),
    Delta(u32, u32, u32),
}

fn scene_id(heap: &Heap, scene: u32) -> u32 {
    let words = &heap.blocks[&scene];
    SceneStateWord::from_scene_17d60(words).unwrap()
}

struct Boundary<'a> {
    ngi: &'a mut Ngi,
    dx7: &'a mut Dx7,
    events: Vec<Event>,
    local_open: bool,
    errno: u32,
    manual: manual::ManualFixture,
}

// The target owner stays in its original allocation while its prefix is
// borrowed by +10030. Other addresses continue to refer to the same heap.
struct Impact<'a> {
    heap: &'a mut Heap,
    events: &'a mut Vec<Event>,
}

impl PhysicalImpactHost for Impact<'_> {
    type Error = &'static str;

    fn read_byte(&mut self, _: &ControlInitImage, address: u32) -> Result<u8, Self::Error> {
        Ok((self.heap.word(address & !3, 0x10030) >> ((address & 3) * 8)) as u8)
    }
    fn read_word(&mut self, _: &ControlInitImage, address: u32) -> Result<u32, Self::Error> {
        Ok(self.heap.word(address, 0x10030))
    }
    fn identity(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<u32, Self::Error> {
        assert_eq!(receiver, owner[0x1c / 4]);
        Ok(scene_id(self.heap, receiver))
    }
    fn query_sphere(
        &mut self,
        _: &mut ControlInitImage,
        _: u32,
        _: u32,
        _: u32,
        _: &mut [u32; 4],
        _: u32,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<(), Self::Error> {
        Err("AniMesh +0xf3b0 mesh geometry required")
    }
    fn apply_delta(
        &mut self,
        _: &mut ControlInitImage,
        ordinal: u32,
        delta: u32,
        accumulate: u32,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<(), Self::Error> {
        self.events.push(Event::Delta(ordinal, delta, accumulate));
        Err(TARGET_DELTA)
    }
}

impl Boundary<'_> {
    fn prepare(
        &mut self,
        owner: u32,
        ordinal: u32,
        record: u32,
        stack: &mut X87Stack,
    ) -> Result<(), &'static str> {
        assert_eq!(owner, TARGET);
        self.events.push(Event::Prepare(ordinal, record));
        let mut storage = self
            .ngi
            .heap
            .blocks
            .remove(&TARGET)
            .ok_or("missing target owner")?;
        let image: &mut ControlInitImage = storage.as_mut_slice().try_into().unwrap();
        let result = apply_physical_impact_10030(
            image,
            NonZeroU32::new(TARGET).unwrap(),
            ordinal,
            record,
            &mut Impact {
                heap: &mut self.ngi.heap,
                events: &mut self.events,
            },
            stack,
            &mut self.errno,
        );
        assert!(self.ngi.heap.blocks.insert(TARGET, storage).is_none());
        result
    }
}

impl PhysicalRefreshHost for Boundary<'_> {
    type Error = &'static str;

    fn read_word(&mut self, _: &ControlInitImage, address: u32) -> Result<u32, Self::Error> {
        Ok(self.ngi.heap.word(address, 0x12ce0))
    }
    fn write_word(
        &mut self,
        _: &mut ControlInitImage,
        address: u32,
        value: u32,
    ) -> Result<(), Self::Error> {
        self.ngi.heap.set_word(address, value, 0x12ce0);
        Ok(())
    }
    fn collect(
        &mut self,
        owner: &mut ControlInitImage,
        terrain: u32,
        sphere: &mut [u32; 4],
        mask: &mut u32,
        stack: &mut X87Stack,
    ) -> Result<(u32, u32), Self::Error> {
        assert_eq!(terrain, owner[0x44 / 4]);
        assert_eq!(*mask, 0x61c);
        assert!(sphere[3] != 0);
        self.events.push(Event::Collect);
        let heap = &mut self.ngi.heap;
        assert!(heap
            .blocks
            .insert(COLLECT_SPHERE, sphere.to_vec())
            .is_none());
        assert!(heap.blocks.insert(COLLECT_MASK, vec![*mask]).is_none());
        assert!(heap.blocks.insert(COLLECT_OUTPUT, vec![0]).is_none());
        let result = collect_world(
            self.ngi,
            self.dx7,
            terrain,
            COLLECT_SPHERE,
            COLLECT_MASK,
            COLLECT_OUTPUT,
            stack,
            &mut self.errno,
        );
        let heap = &mut self.ngi.heap;
        let count = result.map_err(|error| {
            eprintln!("Terrain +0x174b0: {error:?}");
            "Terrain +0x174b0"
        })?;
        let data = heap.word(COLLECT_OUTPUT, 0x174f1);
        assert_eq!(data, heap.word(terrain + 0x88, 0x174ea));
        assert_eq!(count, heap.word(terrain + 0x8c, 0x174f3));
        assert_eq!(count, 1);
        assert_eq!(heap.word(data, 0x173fb), OBJECT);
        assert_eq!(heap.word(COLLECT_MASK, 0), *mask);
        assert_eq!(heap.blocks[&COLLECT_SPHERE], sphere.as_slice());
        heap.blocks.remove(&COLLECT_SPHERE).unwrap();
        heap.blocks.remove(&COLLECT_MASK).unwrap();
        heap.blocks.remove(&COLLECT_OUTPUT).unwrap();
        Ok((count, data))
    }
    fn find(
        &mut self,
        owner: &mut ControlInitImage,
        queue: u32,
        key: u32,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        assert_eq!(queue, owner[0x40 / 4]);
        self.events.push(Event::Find(key));
        Ok(lookup_registered_from_queue(self.ngi, queue, key, 0x120).unwrap_or(0))
    }
    fn identity(
        &mut self,
        _: &mut ControlInitImage,
        receiver: u32,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        Ok(scene_id(&self.ngi.heap, receiver))
    }
    fn query_action(
        &mut self,
        _: &mut ControlInitImage,
        object: u32,
        _: &mut X87Stack,
    ) -> Result<Option<u32>, Self::Error> {
        let heap = &self.ngi.heap;
        let table = heap.word(object, 0x1320);
        assert_eq!(table, MESH_BASE + 0x201d4);
        assert_eq!(heap.word(table, 0x1320), MESH_BASE + 0x1320);
        let mut out = 0;
        let status = query_interface_1320(
            heap.word(object + 4, 0x1320),
            0x16,
            &mut out,
            |offset| Ok(heap.word(object + offset, 0x1320)),
            |_, _, _| Err("unexpected outer scene"),
        )?;
        self.events.push(Event::Query(object, out));
        assert_eq!((status, out), (1, TARGET + 4));
        Ok((out != 0).then_some(out))
    }
    fn apply_action(
        &mut self,
        _: &mut ControlInitImage,
        action: u32,
        record: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        let table = self.ngi.heap.word(action, 0xebc0);
        assert_eq!(table, SECONDARY_TABLE);
        assert_eq!(
            self.ngi.heap.word(table + 0x20, 0xebc0),
            CONTROL_BASE + 0xebc0
        );
        self.events.push(Event::Ingress(action, record));
        damage_ingress_ebc0(self, action, record, stack)
    }
    fn owner_call(
        &mut self,
        _: &mut ControlInitImage,
        _: PhysicalOwnerCall,
        _: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        Err("source provider operation outside this fixture")
    }
    fn update_provider(
        &mut self,
        _: &mut ControlInitImage,
        _: u32,
        _: u32,
        _: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        Err("source provider update outside this fixture")
    }
    fn allocate(
        &mut self,
        _: &ControlInitImage,
        _: u32,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        Err("source queue growth outside this fixture")
    }
    fn release(
        &mut self,
        _: &ControlInitImage,
        _: u32,
        _: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        Err("source queue release outside this fixture")
    }
}

impl ShieldAbsorbHost for Boundary<'_> {
    type Error = &'static str;
    fn read_word(&mut self, address: u32) -> Result<u32, Self::Error> {
        Ok(self.ngi.heap.word(address, 0xebc0))
    }
    fn write_word(&mut self, address: u32, value: u32) -> Result<(), Self::Error> {
        self.ngi.heap.set_word(address, value, 0xebc0);
        Ok(())
    }
    fn scene_id(&mut self, receiver: u32, _: &mut X87Stack) -> Result<u32, Self::Error> {
        Ok(scene_id(&self.ngi.heap, receiver))
    }
    fn position(
        &mut self,
        _: u32,
        _: u32,
        _: &mut [u32; 4],
        _: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        Err("shield position outside this fixture")
    }
    fn sector(&mut self, _: u32, _: u32, _: &mut X87Stack) -> Result<u32, Self::Error> {
        Err("shield sector outside this fixture")
    }
    fn capacity(&mut self, _: u32, _: u32, _: &mut X87Stack) -> Result<(), Self::Error> {
        Err("shield capacity outside this fixture")
    }
    fn adjust(&mut self, _: u32, _: u32, _: u32, _: &mut X87Stack) -> Result<(), Self::Error> {
        Err("shield adjustment outside this fixture")
    }
}

impl DamageIngressHost for Boundary<'_> {
    fn read_byte(&mut self, address: u32) -> Result<u8, Self::Error> {
        Ok((self.ngi.heap.word(address & !3, 0xebc0) >> ((address & 3) * 8)) as u8)
    }
    fn reverse_scratch(&mut self) -> u32 {
        0
    }
    fn open_record(&mut self, words: [u32; 18]) -> Result<u32, Self::Error> {
        assert!(!self.local_open);
        self.local_open = true;
        assert!(self.ngi.heap.blocks.insert(LOCAL, words.to_vec()).is_none());
        Ok(LOCAL)
    }
    fn close_record(&mut self, address: u32) {
        assert_eq!(address, LOCAL);
        assert!(self.local_open);
        self.local_open = false;
        self.ngi.heap.blocks.remove(&LOCAL).unwrap();
    }
    fn notify_scene(
        &mut self,
        scene: u32,
        first: u32,
        second: u32,
        source: u32,
        _: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        assert_eq!((scene, first, second), (OBJECT, 0x10, 0x19));
        self.events.push(Event::Notify(scene, source));
        let owner = self.ngi.heap.word(scene + 0x184, 0x1370);
        self.manual.notify(self.ngi, owner, first, second, source)
    }
    fn reverse_count(&mut self, _: u32, _: &mut X87Stack) -> Result<u32, Self::Error> {
        Err("shield reverse count outside this fixture")
    }
    fn reverse_kind(&mut self, _: u32, _: u32, _: &mut X87Stack) -> Result<u32, Self::Error> {
        Err("shield reverse kind outside this fixture")
    }
    fn reverse_query(
        &mut self,
        _: u32,
        _: u32,
        _: u32,
        _: &mut u32,
        _: &mut X87Stack,
    ) -> Result<u8, Self::Error> {
        Err("shield reverse query outside this fixture")
    }
    fn query_owner(
        &mut self,
        _: u32,
        _: u32,
        _: &mut u32,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        Err("shield owner query outside this fixture")
    }
    fn reverse_commit(&mut self, _: u32, _: u32, _: &mut X87Stack) -> Result<(), Self::Error> {
        Err("shield reverse commit outside this fixture")
    }
    fn prepare_recipient(
        &mut self,
        owner: u32,
        ordinal: u32,
        record: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        self.prepare(owner, ordinal, record, stack)
    }
    fn dispatch_recipient(
        &mut self,
        owner: u32,
        ordinal: u32,
        record: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        assert_eq!(owner, TARGET);
        let table = self.ngi.heap.word(owner, 0x102a0);
        assert_eq!(table, PRIMARY_TABLE);
        assert_eq!(
            self.ngi.heap.word(table + 0x64, 0x102a0),
            CONTROL_BASE + 0x102a0
        );
        assert_eq!(self.ngi.heap.word(owner + 0x50, 0x102a0), 4);
        self.events.push(Event::Dispatch(ordinal, record));
        let mut mxcsr = 0x1f80;
        let mut length_cell = 0;
        detach_102a0(
            self,
            ordinal,
            record,
            &mut DetachedArithmetic {
                stack,
                mxcsr: &mut mxcsr,
                length_cell: &mut length_cell,
            },
        )
        .map(|_| ())
        .map_err(|_| "Control +0x102a0")
    }
    fn enable_recipient(
        &mut self,
        _: u32,
        _: u32,
        _: u32,
        _: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        Err("Control +0x11130 live target required")
    }
    fn reset_recipient(
        &mut self,
        _: u32,
        _: u32,
        _: u32,
        _: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        Err("Control +0x11220 live target required")
    }
}

// The detached motion setting is zero in this fixture. The native entry
// returns before accessing any geometry or queue fields.
impl ImpactHost for Boundary<'_> {
    type Error = &'static str;
    fn enabled(&mut self) -> u8 {
        0
    }
    fn owner_class(&mut self) -> u32 {
        unreachable!()
    }
    fn clock(&mut self) -> Result<u32, Self::Error> {
        unreachable!()
    }
    fn duration(&mut self) -> u32 {
        unreachable!()
    }
    fn provider_base(&mut self) -> u32 {
        unreachable!()
    }
    fn provider_count(&mut self) -> u32 {
        unreachable!()
    }
    fn provider_read(&mut self, _: u32) -> Result<u32, Self::Error> {
        unreachable!()
    }
    fn provider_write(&mut self, _: u32, _: u32) -> Result<(), Self::Error> {
        unreachable!()
    }
    fn scene(&mut self, _: &mut DetachedArithmetic<'_>) -> Result<u32, Self::Error> {
        unreachable!()
    }
    fn bounds_receiver(&mut self) -> u32 {
        unreachable!()
    }
    fn bounds(
        &mut self,
        _: u32,
        _: u32,
        _: u32,
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<[u32; 24], Self::Error> {
        unreachable!()
    }
    fn mesh(&mut self) -> u32 {
        unreachable!()
    }
    fn node_pose(
        &mut self,
        _: u32,
        _: u32,
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<[u32; 16], Self::Error> {
        unreachable!()
    }
    fn damage_word(&mut self, _: u32, _: u32) -> Result<u32, Self::Error> {
        unreachable!()
    }
    fn damage_kind(&mut self, _: u32) -> Result<u32, Self::Error> {
        unreachable!()
    }
    fn motion_queue(&mut self) -> &mut DetachedQueue<0x88> {
        unreachable!()
    }
    fn change_flags(
        &mut self,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<(), Self::Error> {
        unreachable!()
    }
}

// The grid and mesh are controlled scene data. The queue, World and registered
// Agent retain their normal identities throughout collection and dispatch.
fn install_collect_scene(ngi: &mut Ngi) {
    for (base, words) in [
        (LAND, 0x7d40 / 4),
        (GRID, 9),
        (ROW, 3),
        (CHILDREN, 1),
        (MESH - 4, 0x300 / 4),
    ] {
        assert!(ngi.heap.blocks.insert(base, vec![0; words]).is_none());
    }
    for (address, value) in [
        (LAND, 0x1006_44d0),
        (LAND + 4, 0x1006_4474),
        (LAND + 0x138, 0x1006_4404),
        (LAND + 0x7b60, GRID),
        (LAND + 0x7b70, ROW),
        (GRID + 0x14, 0x3f80_0000),
        (GRID + 0x18, 0x3f80_0000),
        (GRID + 0x1c, 1),
        (GRID + 0x20, 1),
        (ROW, CHILDREN),
        (ROW + 4, 1),
        (CHILDREN, OBJECT),
        (MESH, MESH_BASE + 0x2053c),
        (MESH + 0x11c, 0x3f80_0000),
        (MESH + 0x160, 0x3f80_0000),
        (MESH + 0x174, 0x3f80_0000),
        (MESH + 0x188, 0x3f80_0000),
        (OBJECT + 0x140, MESH),
        (OBJECT + 0x1f8, MESH),
        (OBJECT + 0x6d8, 3),
    ] {
        ngi.heap.set_word(address, value, 0);
    }
    register_fixture_scene(ngi, OBJECT, 3);
    assert_eq!(ngi.heap.word(OBJECT + 0x120, 0x17d60), TARGET_ID);
    register_fixture_scene(ngi, LAND + 4, 1);
}

fn run(kind: u32, self_hit: bool) -> (Result<(), &'static str>, Vec<Event>, u32) {
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    ngi.acquire_terrain_world_14198(&mut dx7);
    let world = ngi.terrain_get_world_166a0(&mut dx7);
    let mut owner = vec![0; 0x48 / 4];
    owner[0x40 / 4] = ngi.queue_7951f0;
    owner[0x44 / 4] = world;
    assert!(ngi.heap.blocks.insert(OWNER, owner).is_none());
    assert!(ngi.heap.blocks.insert(OBJECT, vec![0; 0x7bc / 4]).is_none());

    let mut source_scene = vec![0; 0x7bc / 4];
    source_scene[0x120 / 4] = 0x1100_0001;
    assert!(ngi.heap.blocks.insert(SOURCE_SCENE, source_scene).is_none());
    // The fixture supplies the primary Agent scene and its outer pointer.
    // Model the IID 0x16 slot published during binding. The loader is not run.
    assert_eq!(ngi.heap.word(OBJECT + 4, 0x1320), 0);
    ngi.heap.set_word(OBJECT, MESH_BASE + 0x201d4, 0x1320);
    let mut agent_table = vec![0; 16];
    agent_table[0] = MESH_BASE + 0x1320;
    agent_table[0x2c / 4] = MESH_BASE + 0x2fd0;
    agent_table[0x3c / 4] = MESH_BASE + 0x17e00;
    assert!(ngi
        .heap
        .blocks
        .insert(MESH_BASE + 0x201d4, agent_table)
        .is_none());
    let mut ray_table = vec![0; 0x28 / 4];
    ray_table[0x20 / 4] = MESH_BASE + 0x142d0;
    ray_table[0x24 / 4] = MESH_BASE + 0x14580;
    assert!(ngi
        .heap
        .blocks
        .insert(MESH_BASE + 0x2053c, ray_table)
        .is_none());
    let mut target_interface = 0;
    assert_eq!(
        query_owner_76f0(TARGET + 0x14, 0x16, 0, &mut target_interface),
        1
    );
    assert_eq!(target_interface, TARGET + 4);
    ngi.heap.set_word(OBJECT + 0x1f0, target_interface, 0x76f0);
    install_collect_scene(&mut ngi);
    let manual = manual::ManualFixture::install(&mut ngi);

    let mut target = vec![0; 0x5c4 / 4];
    target[0] = PRIMARY_TABLE;
    target[1] = SECONDARY_TABLE;
    target[0x1c / 4] = OBJECT;
    target[0x50 / 4] = 4;
    target[0x55c / 4] = TARGET_ROW;
    target[0x560 / 4] = 1;
    assert!(ngi.heap.blocks.insert(TARGET, target).is_none());
    // The two adjacent Control vtables overlap in this image.
    let mut tables = vec![0; 0xac / 4];
    tables[0] = CONTROL_BASE + 0x7fc0;
    tables[0x20 / 4] = CONTROL_BASE + 0xebc0;
    tables[0x44 / 4] = CONTROL_BASE + 0x77f0;
    tables[0xa8 / 4] = CONTROL_BASE + 0x102a0;
    assert!(ngi.heap.blocks.insert(SECONDARY_TABLE, tables).is_none());
    let mut row = vec![0; 0x2c / 4];
    row[4 / 4] = u32::MAX;
    // Area dispatch reaches +102a0 with the existing damage flag set.
    row[0x28 / 4] = if kind == 2 { 0 } else { 0x10 };
    assert!(ngi.heap.blocks.insert(TARGET_ROW, row).is_none());
    assert!(ngi.heap.blocks.insert(TYPE, vec![kind]).is_none());
    let mut record = vec![0; 0x48 / 4];
    record[0] = TYPE;
    record[4 / 4] = if self_hit { TARGET_ID } else { 0x1100_0001 };
    record[8 / 4] = if self_hit { 0 } else { u32::MAX };
    record[0x0c / 4] = TARGET_ID;
    record[0x18 / 4] = 0x1100_0001;
    record[0x34 / 4] = 0x3f80_0000;
    record[0x38 / 4] = 0x3f80_0000;
    let original = record.clone();
    assert!(ngi.heap.blocks.insert(RECORD, record).is_none());

    let mut source = ngi.heap.blocks.remove(&OWNER).unwrap();
    source.resize(0x5c4 / 4, 0);
    source[0x1c / 4] = SOURCE_SCENE;
    source[0x44 / 4] = world;
    source[0x57c / 4] = RECORD;
    source[0x580 / 4] = 1;
    source[0x584 / 4] = 1;
    let image: &mut ControlInitImage = source.as_mut_slice().try_into().unwrap();
    let mut host = Boundary {
        ngi: &mut ngi,
        dx7: &mut dx7,
        events: Vec::new(),
        local_open: false,
        errno: 0x1234_5678,
        manual,
    };
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3f00_0000);
    let result = update_physical_12ce0(
        image,
        NonZeroU32::new(OWNER).unwrap(),
        &mut host,
        &mut stack,
    );
    let count = image[0x580 / 4];
    assert!(!host.local_open);
    host.manual.finish(host.ngi);
    assert_eq!(host.errno, 0x1234_5678);
    assert_eq!(host.ngi.heap.blocks[&RECORD], original);
    assert_eq!(stack.fstp_m32(), 0x3f00_0000);
    let events = std::mem::take(&mut host.events);
    assert!(host.ngi.heap.blocks.insert(OWNER, source).is_none());
    // The fixture registers controlled scenes directly. Clear their class
    // lists before closing the queue, without claiming an unregister test.
    for index in [3001, 3002, 9003, 9004] {
        host.ngi.classes_3a758[index] = 0;
    }
    let landscape_children = host.ngi.heap.word(LAND + 0x7c0c, 0x106b0);
    if landscape_children != 0 {
        delete_block(&mut host.ngi.heap, host.dx7, landscape_children, 0x106b0);
    }
    for address in [LAND, GRID, ROW, CHILDREN, MESH - 4] {
        host.ngi.heap.blocks.remove(&address).unwrap();
    }
    ngi.close_terrain_world_144fa(&mut dx7);
    ngi.close_world_queue_136b1(&mut dx7);
    (result, events, count)
}

#[test]
fn registered_damage_uses_original_record_and_primary_scene() {
    let (result, events, count) = run(2, true);
    assert_eq!(result, Ok(()));
    assert_eq!(count, 0);
    assert_eq!(
        events,
        [
            Event::Find(TARGET_ID),
            Event::Query(OBJECT, TARGET + 4),
            Event::Ingress(TARGET + 4, RECORD),
            Event::Notify(OBJECT, 0x1100_0001),
            Event::Prepare(0, RECORD),
        ]
    );

    for kind in [3, 4] {
        let (result, events, count) = run(kind, false);
        assert_eq!(result, Ok(()));
        assert_eq!(count, 0);
        assert_eq!(
            events,
            [
                Event::Collect,
                Event::Query(OBJECT, TARGET + 4),
                Event::Ingress(TARGET + 4, RECORD),
                Event::Notify(OBJECT, 0x1100_0001),
                Event::Prepare(0, LOCAL),
                Event::Dispatch(0, LOCAL),
            ]
        );
    }
}

#[test]
fn nonzero_direct_damage_stops_at_the_live_amount_recipient() {
    let (result, events, count) = run(2, false);
    assert_eq!(result, Err(TARGET_DELTA));
    assert_eq!(count, 1);
    assert_eq!(
        events,
        [
            Event::Find(TARGET_ID),
            Event::Query(OBJECT, TARGET + 4),
            Event::Ingress(TARGET + 4, RECORD),
            Event::Notify(OBJECT, 0x1100_0001),
            Event::Prepare(0, RECORD),
            Event::Delta(0, 0xbf80_0000, 1),
        ]
    );
}
