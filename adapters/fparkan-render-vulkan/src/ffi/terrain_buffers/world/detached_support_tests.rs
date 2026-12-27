//! Control's detached tick calls the acquired World slot +0x20.

use super::ray::{cast_world_ray, WorldRayError};
use super::tests::control_world_scalar;
use super::*;
use crate::ffi::dx7_tests::started_textures;
use fparkan_x87::{
    control::{
        detached::{
            impulse::{advance_detached_13180, DetachedArithmetic, DetachedTickHost},
            queue::DetachedQueue,
        },
        support::SupportReply,
    },
    terrain::world::ray::{RayError, RayHit},
    terrain::world::set_world_scalar_17ad0,
    X87Stack,
};

const LAND: u32 = 0x3100_0000;
const GRID: u32 = 0x3101_0000;
const NODES: u32 = 0x3102_0000;
const SLOTS: u32 = 0x3103_0000;
const DIRECTORY: u32 = 0x3104_0000;
const FACE: u32 = 0x3105_0000;
const POSITIONS: u32 = 0x3106_0000;
const CHILD_ROWS: u32 = 0x3107_0000;
const NOW: u32 = 0x447a_0000;
const DEADLINE: u32 = 0x44fa_0000;
const POINT: [u32; 4] = [0, 0, 0x3f80_0000, 0x3f80_0000];
const EQUAL_POINT: [u32; 4] = [0, 0, 0x3fc0_0000, 0x3f80_0000];
const KEY: [u32; 5] = [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX];

// One horizontal triangle at z=0.5. The child row is empty.
fn install_landscape(ngi: &mut Ngi) {
    let heap = &mut ngi.heap;
    for (base, size) in [
        (LAND, 0x7d40),
        (GRID, 0x24),
        (NODES, 0x28),
        (SLOTS, 0x90),
        (DIRECTORY, 8),
        (FACE, 0x1c),
        (POSITIONS, 0x24),
        (CHILD_ROWS, 12),
    ] {
        assert!(heap.blocks.insert(base, vec![0; size / 4]).is_none());
    }
    for (address, value) in [
        (LAND, 0x1006_44d0),
        (LAND + 4, 0x1006_4474),
        (LAND + 0x124, 0x1234),
        (LAND + 0x138, 0x1006_4404),
        (LAND + 0x13c, 0x1006_43d0),
        (LAND + 0x148, NODES),
        (LAND + 0x14c, SLOTS),
        (LAND + 0x170, LAND + 0x7c48),
        (LAND + 0x278, DIRECTORY),
        (LAND + 0x27c, 1),
        (LAND + 0x294, POSITIONS),
        (LAND + 0x298, 12),
        (LAND + 0x7b60, GRID),
        (LAND + 0x7b64, CHILD_ROWS),
        (LAND + 0x7b70, CHILD_ROWS),
        (SLOTS + 0x8c, 0x0001_0000),
        (DIRECTORY, FACE),
        (FACE + 8, 0x0001_0000),
        (FACE + 0xc, 2),
        (FACE + 0x18, 0x7fff),
        (GRID + 0xc, 0x3f80_0000),
        (GRID + 0x10, 0x3f80_0000),
        (GRID + 0x14, 0x3f80_0000),
        (GRID + 0x18, 0x3f80_0000),
        (GRID + 0x1c, 1),
        (GRID + 0x20, 1),
    ] {
        heap.set_word(address, value, 0);
    }
    for (i, value) in [
        (-10.0_f32).to_bits(),
        (-10.0_f32).to_bits(),
        0.5_f32.to_bits(),
        10.0_f32.to_bits(),
        (-10.0_f32).to_bits(),
        0.5_f32.to_bits(),
        0,
        10.0_f32.to_bits(),
        0.5_f32.to_bits(),
    ]
    .into_iter()
    .enumerate()
    {
        heap.set_word(POSITIONS + i as u32 * 4, value, 0);
    }
    ngi.classes_3a758[3001] = 1;
    ngi.classes_3a758[3002] = LAND + 4;
}

struct Host<'a> {
    ngi: &'a mut Ngi,
    dx7: &'a mut Dx7,
    owner: [u32; 18],
    queue: DetachedQueue<0x88>,
    point: [u32; 4],
    two_rows: bool,
    node: u32,
    flags: [u32; 3],
    deadline: u32,
    queries: Vec<(u32, SupportReply, SupportReply)>,
    writes: Vec<(u32, u32)>,
    survivor: Option<[u8; 0x88]>,
    cascades: u32,
    events: Vec<&'static str>,
    reads: Vec<(u32, u32)>,
    published: Vec<(u32, [u32; 16])>,
}

impl Host<'_> {
    fn world(&self) -> u32 {
        self.owner[0x44 / 4]
    }
}

impl DetachedTickHost for Host<'_> {
    type Error = RayError<WorldRayError>;

    fn queue(&mut self) -> &mut DetachedQueue<0x88> {
        self.events.push("queue");
        &mut self.queue
    }
    fn extent(
        &mut self,
        mode: u32,
        out: &mut [u32; 4],
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<(), Self::Error> {
        self.events.push("extent");
        assert_eq!((mode, *out), (2, [0; 4]));
        out[3] = 0x3f80_0000;
        Ok(())
    }
    fn gravity_ptr(&mut self, _: &mut DetachedArithmetic<'_>) -> Result<u32, Self::Error> {
        self.events.push("gravity");
        let world = self.world();
        assert_eq!(world, self.ngi.world_7951a4);
        let address = &self.ngi.heap.blocks[&world][3] as *const u32;
        let scalar = control_world_scalar(self.ngi, world, 0x131d1, 0x131d8)
            .expect("Control's retained World scalar");
        assert!(std::ptr::eq(scalar, address));
        Ok(world + 0xc)
    }
    fn read_scalar(&mut self, address: u32) -> Result<u32, Self::Error> {
        self.events.push("read");
        assert_eq!(address, self.world() + 0xc);
        let value = self.ngi.heap.word(address, 0x131d8);
        self.reads.push((address, value));
        Ok(value)
    }
    fn publish(
        &mut self,
        node: u32,
        mode: u32,
        matrix: &[u32; 16],
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<(), Self::Error> {
        assert_eq!(mode, 2);
        assert!(node == 1 || self.two_rows && node == 2);
        self.events.push("publish");
        self.published.push((node, *matrix));
        Ok(())
    }
    fn scene(&mut self, _: &mut DetachedArithmetic<'_>) -> Result<u32, Self::Error> {
        Ok(1)
    }
    fn collider(
        &mut self,
        scene: u32,
        node: u32,
        mode: u32,
        out: &mut [u32; 4],
        options: &[u32; 4],
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<(), Self::Error> {
        assert_eq!(
            (scene, mode, *out, *options),
            (1, 2, [0; 4], [0xfff, 0, 0, 1])
        );
        self.node = node;
        *out = if self.two_rows && node == 2 {
            EQUAL_POINT
        } else {
            self.point
        };
        Ok(())
    }
    fn query(
        &mut self,
        selector: u32,
        point: &[u32; 4],
        request: &[u32; 8],
        reply: &mut SupportReply,
        fp: &mut DetachedArithmetic<'_>,
    ) -> Result<u32, Self::Error> {
        let expected_point = if self.two_rows && self.node == 2 {
            EQUAL_POINT
        } else {
            self.point
        };
        assert_eq!(
            (selector, *point, *request),
            (2, expected_point, [0xa, 0, 0, 0, 0, 8, 0, 0])
        );
        if self.two_rows && self.node == 2 {
            self.survivor = Some(*self.queue.active_row(1).unwrap());
        }
        self.events.push("query");
        let world = self.world();
        assert_eq!(world, self.ngi.world_7951a4);
        let table = self.ngi.heap.word(world, 0x134c1);
        let method = self.ngi.heap.word(table + 0x20, 0x134c1);
        let before = *reply;
        let mut tail = [reply.hit[0], reply.hit[1], reply.hit[2], reply.distance];
        let result = cast_world_ray(
            &mut self.ngi.heap,
            fp.stack,
            self.dx7,
            &self.ngi.classes_3a758,
            &mut self.ngi.terrain_buffers.errno_73b9c,
            world,
            method,
            selector,
            point[..3].try_into().unwrap(),
            request,
            &mut RayHit::new(&mut reply.key, &mut tail),
        );
        reply.hit.copy_from_slice(&tail[..3]);
        reply.distance = tail[3];
        if let Ok(eax) = result {
            self.queries.push((eax, before, *reply));
        }
        result
    }
    fn provider_flags(&mut self, node: u32) -> Result<u32, Self::Error> {
        assert_eq!(node, 1);
        assert_eq!(self.queue.count(), u32::from(self.two_rows));
        Ok(self.flags[node as usize])
    }
    fn set_provider_flags(&mut self, node: u32, flags: u32) -> Result<(), Self::Error> {
        assert_eq!(node, 1);
        assert_eq!(self.queue.count(), u32::from(self.two_rows));
        self.flags[node as usize] = flags;
        self.writes.push((node, flags));
        Ok(())
    }
    fn cascade(
        &mut self,
        first: u32,
        second: u32,
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<(), Self::Error> {
        assert_eq!((first, second), (0, 1));
        assert_eq!(self.queue.count(), u32::from(self.two_rows));
        self.cascades += 1;
        Ok(())
    }
    fn owner_deadline(&mut self) -> u32 {
        self.deadline
    }
    fn set_owner_deadline(&mut self, value: u32) {
        self.deadline = value;
    }
    fn extension(&mut self) -> u32 {
        0
    }
}

fn make_host<'a>(
    ngi: &'a mut Ngi,
    dx7: &'a mut Dx7,
    world: u32,
    point: [u32; 4],
    two_rows: bool,
) -> Host<'a> {
    let mut row = [0; 0x88];
    for (offset, value) in [
        (0, NOW),
        (0x24, 0x3f80_0000),
        (0x38, 0x3f80_0000),
        (0x4c, 0x3f80_0000),
        (0x60, 0x3f80_0000),
        (0x64, 1),
        (0x6c, DEADLINE),
    ] {
        row[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    let mut second = row;
    second[0x64..0x68].copy_from_slice(&2_u32.to_le_bytes());
    second[0x69] = 0x5a;
    let rows = if two_rows {
        vec![row, second, [0xe4; 0x88]]
    } else {
        vec![row, [0xe4; 0x88]]
    };
    let mut owner = [0; 18];
    owner[0x44 / 4] = world;
    Host {
        ngi,
        dx7,
        owner,
        queue: DetachedQueue::from_slots(0, 1 + u32::from(two_rows), rows).unwrap(),
        point,
        two_rows,
        node: 0,
        flags: [0, 0x40, 0x40],
        deadline: 0,
        queries: Vec::new(),
        writes: Vec::new(),
        survivor: None,
        cascades: 0,
        events: Vec::new(),
        reads: Vec::new(),
        published: Vec::new(),
    }
}

fn tick<'a>(
    ngi: &'a mut Ngi,
    dx7: &'a mut Dx7,
    world: u32,
    point: [u32; 4],
    two_rows: bool,
) -> Host<'a> {
    let mut host = make_host(ngi, dx7, world, point, two_rows);
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    advance_detached_13180(
        &mut host,
        NOW,
        &mut DetachedArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            length_cell: &mut cell,
        },
    )
    .unwrap();
    host
}

fn check_gravity_trace(host: &Host<'_>, gravity: u32) {
    assert_eq!(&host.events[..4], &["extent", "gravity", "read", "queue"]);
    assert_eq!(host.events.iter().filter(|&&e| e == "gravity").count(), 1);
    assert_eq!(host.events.iter().filter(|&&e| e == "read").count(), 1);
    assert_eq!(host.reads, [(host.world() + 0xc, gravity)]);
    assert_eq!(
        host.published.iter().map(|p| p.0).collect::<Vec<_>>(),
        [2, 1]
    );
    assert_eq!(host.queries.iter().map(|q| q.0).collect::<Vec<_>>(), [1, 1]);
    assert_eq!(host.queue.count(), 2);
    assert!(host.writes.is_empty());
    assert_eq!(host.cascades, 0);
}

fn clear_tick_trace(host: &mut Host<'_>) {
    host.events.clear();
    host.reads.clear();
    host.published.clear();
    host.queries.clear();
    host.survivor = None;
}

#[test]
fn detached_tick_reads_the_live_world_gravity_once_before_traversal() {
    const INPUT: u32 = 0x4f00_0000;
    const SECOND: u32 = 0x44fa_0000;
    const LATER: u32 = 0x457a_0000;
    const GRAVITY: u32 = 0x4120_0000;
    const NEW_GRAVITY: u32 = 0x41a0_0000;

    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    ngi.acquire_terrain_world_14198(&mut dx7);
    let world = ngi.world_7951a4;
    assert_ne!(world, 0);
    assert_eq!(ngi.terrain_get_world_166a0(&mut dx7), world);
    install_landscape(&mut ngi);
    let mut host = make_host(&mut ngi, &mut dx7, world, EQUAL_POINT, true);
    for index in 0..2 {
        let row = host.queue.active_row_mut(index).unwrap();
        row[..4].copy_from_slice(&0_u32.to_le_bytes());
        row[0x6c..0x70].copy_from_slice(&LATER.to_le_bytes());
    }
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut fp = DetachedArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        length_cell: &mut cell,
    };
    advance_detached_13180(&mut host, NOW, &mut fp).unwrap();
    check_gravity_trace(&host, GRAVITY);
    assert_eq!(host.published[0].1, host.published[1].1);

    // Save the complete second-tick input for a control replay at old gravity.
    let mut rows: Vec<_> = host.queue.active_rows().unwrap().copied().collect();
    rows.push([0xe4; 0x88]);
    let heap = host.ngi.heap.clone();
    let errno = host.ngi.terrain_buffers.errno_73b9c;
    let saved_stack = *fp.stack;
    let saved_mxcsr = *fp.mxcsr;
    let saved_cell = *fp.length_cell;
    let deadline = host.deadline;
    clear_tick_trace(&mut host);
    advance_detached_13180(&mut host, SECOND, &mut fp).unwrap();
    check_gravity_trace(&host, GRAVITY);
    let control = host.published.clone();

    host.queue = DetachedQueue::from_slots(0, 2, rows).unwrap();
    host.ngi.heap = heap;
    host.ngi.terrain_buffers.errno_73b9c = errno;
    host.deadline = deadline;
    *fp.stack = saved_stack;
    *fp.mxcsr = saved_mxcsr;
    *fp.length_cell = saved_cell;
    clear_tick_trace(&mut host);

    // Terrain slot +0x14 writes the same word returned by slot +0x10.
    let table = host.ngi.heap.word(world, 0x17ad0);
    assert_eq!(host.ngi.heap.word(table + 0x14, 0x17ad0), TERRAIN + 0x17ad0);
    assert!(!host.ngi.heap.mapped(INPUT));
    host.ngi.heap.blocks.insert(INPUT, vec![NEW_GRAVITY]);
    let mut expected = host.ngi.heap.clone();
    expected.set_word(world + 0xc, NEW_GRAVITY, 0x17ad0);
    assert_eq!(
        set_world_scalar_17ad0(&mut host.ngi.heap, world, INPUT),
        INPUT
    );
    assert_eq!(host.ngi.heap, expected);
    host.ngi.heap.blocks.remove(&INPUT).unwrap();

    advance_detached_13180(&mut host, SECOND, &mut fp).unwrap();
    check_gravity_trace(&host, NEW_GRAVITY);
    assert_eq!(host.published[0].1, host.published[1].1);
    assert_ne!(host.published[0].1[11], control[0].1[11]);
    assert_eq!(host.world(), world);
    drop(host);
    ngi.classes_3a758[3001] = 0;
    ngi.classes_3a758[3002] = 0;
    for address in [
        LAND, GRID, NODES, SLOTS, DIRECTORY, FACE, POSITIONS, CHILD_ROWS,
    ] {
        ngi.heap.blocks.remove(&address).unwrap();
    }
    ngi.close_terrain_world_144fa(&mut dx7);
    ngi.close_world_queue_136b1(&mut dx7);
}

#[test]
fn detached_tick_queries_the_acquired_world() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    ngi.acquire_terrain_world_14198(&mut dx7);
    let world = ngi.world_7951a4;
    assert_ne!(world, 0);
    assert_eq!(ngi.terrain_get_world_166a0(&mut dx7), world);
    assert_eq!(ngi.heap.word(world + 8, 0x134c1), ngi.queue_7951f0);

    // An empty class-1 queue does not write even the distance word.
    let host = tick(&mut ngi, &mut dx7, world, POINT, false);
    assert_eq!(host.queries.len(), 1);
    let (eax, before, after) = host.queries[0];
    assert_eq!(
        (eax, before, after),
        (
            0,
            SupportReply {
                key: KEY,
                hit: [None; 3],
                distance: None
            },
            before
        )
    );
    assert_eq!(
        (host.queue.count(), host.flags[1], host.cascades),
        (1, 0x40, 0)
    );
    drop(host);

    install_landscape(&mut ngi);
    let host = tick(&mut ngi, &mut dx7, world, POINT, false);
    assert_eq!(host.queries.len(), 1);
    let (eax, _, after) = host.queries[0];
    assert_eq!(eax, 1, "reply {after:?}");
    assert_eq!(after.key, [0x1234, u32::MAX, 0, 0, 0]);
    assert_eq!(after.hit, [Some(0), Some(0), Some(0x3f00_0000)]);
    assert_eq!(after.distance, Some(0x3e80_0000));
    assert_eq!(
        (host.queue.count(), host.flags[1], host.cascades),
        (0, 0x100, 1)
    );
    assert_eq!(host.writes, [(1, 0), (1, 0x100)]);
    drop(host);

    // Equality at the surface keeps the row alive.
    let host = tick(&mut ngi, &mut dx7, world, EQUAL_POINT, false);
    assert_eq!(host.queries[0].0, 1);
    assert_eq!(
        (host.queue.count(), host.flags[1], host.cascades),
        (1, 0x40, 0)
    );
    assert!(host.writes.is_empty());
    drop(host);

    // The second row survives and is moved over the first before flag writes.
    let host = tick(&mut ngi, &mut dx7, world, POINT, true);
    assert_eq!(host.queries.iter().map(|q| q.0).collect::<Vec<_>>(), [1, 1]);
    assert_eq!(
        (host.queue.count(), host.flags, host.cascades),
        (1, [0, 0x100, 0x40], 1)
    );
    assert_eq!(host.queue.active_row(0).copied(), host.survivor);
    assert_eq!(host.writes, [(1, 0), (1, 0x100)]);
    drop(host);
    // The synthetic landscape was registered directly, without a game owner.
    ngi.classes_3a758[3001] = 0;
    ngi.classes_3a758[3002] = 0;
    for address in [
        LAND, GRID, NODES, SLOTS, DIRECTORY, FACE, POSITIONS, CHILD_ROWS,
    ] {
        ngi.heap.blocks.remove(&address).unwrap();
    }
    ngi.close_terrain_world_144fa(&mut dx7);
    ngi.close_world_queue_136b1(&mut dx7);
}
