use super::*;

#[path = "tests/native.rs"]
mod native;

const IDENTITY: [u32; 16] = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE];
const BASE: u32 = 0x1000;

struct Host {
    enabled: u8,
    class: u32,
    rows: [[u32; 11]; 6],
    queue: DetachedQueue<0x88>,
    events: Vec<u32>,
    damage: [u32; 14],
    kind: u32,
}

impl Host {
    fn new(mass: u32) -> Self {
        let mut rows = [[0; 11]; 6];
        for row in &mut rows {
            row[1] = u32::MAX;
        }
        rows[0][10] = 0x110;
        rows[5][1] = 4;
        rows[5][8] = mass;
        Self {
            enabled: 1,
            class: 4,
            rows,
            queue: DetachedQueue::new(0),
            events: Vec::new(),
            damage: damage(),
            kind: 2,
        }
    }

    fn index(address: u32) -> (usize, usize) {
        let offset = (address - BASE) as usize;
        (offset / 0x2c, (offset % 0x2c) / 4)
    }
}

impl ImpactHost for Host {
    type Error = ();
    fn enabled(&mut self) -> u8 {
        self.enabled
    }
    fn owner_class(&mut self) -> u32 {
        self.class
    }
    fn clock(&mut self) -> Result<u32, ()> {
        Ok(0x4475_0000)
    }
    fn duration(&mut self) -> u32 {
        0x453b_8000
    }
    fn provider_base(&mut self) -> u32 {
        BASE
    }
    fn provider_count(&mut self) -> u32 {
        self.rows.len() as u32
    }
    fn provider_read(&mut self, address: u32) -> Result<u32, ()> {
        let (row, word) = Self::index(address);
        Ok(self.rows[row][word])
    }
    fn provider_write(&mut self, address: u32, value: u32) -> Result<(), ()> {
        let (row, word) = Self::index(address);
        self.rows[row][word] = value;
        Ok(())
    }
    fn scene(&mut self, _: &mut DetachedArithmetic<'_>) -> Result<u32, ()> {
        self.events.push(1);
        Ok(0x2000)
    }
    fn bounds_receiver(&mut self) -> u32 {
        0x2100
    }
    fn bounds(
        &mut self,
        receiver: u32,
        scene: u32,
        ordinal: u32,
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<[u32; 24], ()> {
        assert_eq!((receiver, scene), (0x2100, 0x2000));
        self.events.push(0x200 | ordinal);
        let low = [0x3f80_0000, 0x4000_0000, 0x4040_0000];
        let high = [0x4040_0000, 0x4080_0000, 0x40a0_0000];
        Ok(std::array::from_fn(|i| {
            let corner = i / 3;
            if corner & (1 << (i % 3)) == 0 {
                low[i % 3]
            } else {
                high[i % 3]
            }
        }))
    }
    fn mesh(&mut self) -> u32 {
        0x2200
    }
    fn node_pose(
        &mut self,
        mesh: u32,
        ordinal: u32,
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<[u32; 16], ()> {
        assert_eq!(mesh, 0x2200);
        self.events.push(0x300 | ordinal);
        Ok(IDENTITY)
    }
    fn damage_word(&mut self, damage: u32, offset: u32) -> Result<u32, ()> {
        assert_eq!(damage, 0x3000);
        Ok(self.damage[(offset / 4) as usize])
    }
    fn damage_kind(&mut self, damage: u32) -> Result<u32, ()> {
        assert_eq!(damage, 0x3000);
        Ok(self.kind)
    }
    fn motion_queue(&mut self) -> &mut DetachedQueue<0x88> {
        &mut self.queue
    }
    fn change_flags(
        &mut self,
        mesh: u32,
        ordinal: u32,
        mode: u32,
        mask: u32,
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<(), ()> {
        assert_eq!(mesh, 0x2200);
        assert_eq!((mode, mask), (0x100, 4));
        self.events.push(0x400 | ordinal);
        Ok(())
    }
}

fn damage() -> [u32; 14] {
    let mut damage = [0; 14];
    damage[10] = ONE;
    damage[13] = 0x40a0_0000;
    damage
}

fn run(host: &mut Host, kind: u32) -> (bool, X87Stack, u32, u32) {
    host.kind = kind;
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut fp = DetachedArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        length_cell: &mut cell,
    };
    let appended = detach_102a0(host, 5, 0x3000, &mut fp).unwrap();
    (appended, stack, mxcsr, cell)
}

fn word(row: &[u8; 0x88], offset: usize) -> u32 {
    u32::from_le_bytes(row[offset..offset + 4].try_into().unwrap())
}

#[test]
fn motion_initializer_writes_only_the_first_nine_words() {
    let mut guarded = std::array::from_fn::<_, 0x90, _>(|i| (i as u8).wrapping_add(1));
    let before = guarded;
    let row: &mut [u8; 0x88] = (&mut guarded[4..0x8c]).try_into().unwrap();
    let address = row.as_ptr();
    assert_eq!(initialize_motion_129d0(row).as_ptr(), address);
    assert_eq!(&guarded[..4], &before[..4]);
    assert_eq!(&guarded[4..0x28], &[0; 0x24]);
    assert_eq!(&guarded[0x28..], &before[0x28..]);
}

#[test]
fn native_identity_vectors() {
    // Control 0x102a0, the native detached-impulse probe, node 5.
    for (kind, mass, length, axis, velocity, rotate, csr, cell) in [
        (
            2,
            ONE,
            0x3c23_d70a,
            [0, 0xbf4c_d395, 0x3f19_9eb0],
            [0x3c36_8ccd, 0x3c88_e999, 0x3cb6_8ccd],
            1,
            0x1fa0,
            0x3ebe_2e4b,
        ),
        (
            1,
            ONE,
            0x20ca_6200,
            [0, 0, 0],
            [0x3c36_8ccd, 0x3c88_e999, 0x3cb6_8ccd],
            0,
            0x1f80,
            0x20ca_6200,
        ),
        (
            2,
            0x3f00_0000,
            0x3c23_d70a,
            [0, 0xbf4c_d395, 0x3f19_9eb0],
            [0x3c36_8ccd, 0x3c88_e999, 0x3cb6_8ccd],
            1,
            0x1fa0,
            0x3ebe_2e4b,
        ),
        (
            2,
            0x4409_8000,
            0x3a31_081a,
            [0, 0xbf4c_d0c9, 0x3f19_9c97],
            [0x398d_9d53, 0x39d4_6bfc, 0x3a0d_9d53],
            1,
            0x1fa0,
            0x3a31_081a,
        ),
    ] {
        let mut host = Host::new(mass);
        let (appended, stack, actual_csr, actual_cell) = run(&mut host, kind);
        assert!(appended, "kind={kind} mass={mass:08x} events={:?} csr={actual_csr:08x} cell={actual_cell:08x} sw={:04x}", host.events, stack.status);
        assert_eq!(host.events, [1, 0x205, 0x305, 0x405]);
        assert_eq!(
            (host.queue.count(), host.queue.capacity(), host.rows[5][10]),
            (1, 2, 0x40)
        );
        assert_eq!((actual_csr, actual_cell), (csr, cell));
        let row = host.queue.active_row(0).unwrap();
        assert_eq!(
            (word(row, 0), word(row, 4), word(row, 8)),
            (0x4475_0000, 0, length)
        );
        assert_eq!([word(row, 0xc), word(row, 0x10), word(row, 0x14)], axis);
        assert_eq!(
            [word(row, 0x18), word(row, 0x1c), word(row, 0x20)],
            [0x4000_0000, 0x4040_0000, 0x4080_0000]
        );
        assert_eq!(
            std::array::from_fn::<_, 16, _>(|i| word(row, 0x24 + 4 * i)),
            IDENTITY
        );
        assert_eq!(
            (word(row, 0x64), row[0x68], word(row, 0x6c)),
            (5, rotate, 0x4578_c000)
        );
        assert_eq!([word(row, 0x70), word(row, 0x74), word(row, 0x78)], [0; 3]);
        assert_eq!(
            [word(row, 0x7c), word(row, 0x80), word(row, 0x84)],
            velocity
        );
        assert_eq!(stack.tags, 0xffff);
        assert_eq!(stack.status, if kind == 1 { 0x0120 } else { 0x0020 });
    }
}

#[test]
fn guards_do_not_call_the_scene_or_modify_the_queue() {
    for guard in 0..4 {
        let mut host = Host::new(ONE);
        match guard {
            0 => host.enabled = 0,
            1 => host.class = 3,
            2 => host.rows[5][10] = 0x40,
            _ => host.rows[5][1] = u32::MAX,
        }
        let before = host.rows;
        let (appended, _, csr, cell) = run(&mut host, 2);
        assert!(!appended);
        assert_eq!(host.rows, before);
        assert_eq!(host.queue.count(), 0);
        assert!(host.events.is_empty());
        assert_eq!((csr, cell), (0x1f80, 0));
    }
}
