use super::*;

#[path = "tests/native.rs"]
mod native;

#[test]
fn query_constructor_preserves_the_caller_owned_tail() {
    let mut request = [0xa5a5_5a5a; 8];
    initialize_query_13f60(&mut request, [1, 2, 3, 4, 5, 6]);
    assert_eq!(request, [1, 2, 3, 4, 5, 6, 0xa5a5_5a5a, 0xa5a5_5a5a]);
}

const NOW: u32 = 0x447a_0000;
const DEADLINE: u32 = 0x44fa_0000;
const HIT_POINT: [u32; 4] = [0, 0, 0x4040_0000, 0x3f80_0000];
const PUBLISHED: [u32; 16] = [
    0x3f80_0000,
    0,
    0,
    0x4001_47ae,
    0,
    0x3f80_0000,
    0,
    0xbf85_1eb8,
    0,
    0,
    0x3f80_0000,
    0x4044_dd2f,
    0,
    0,
    0,
    0x3f80_0000,
];
const ROTATED: [u32; 16] = [
    0x3f7e_b898,
    0x3dcc_7575,
    0,
    0x4007_d447,
    0xbdcc_7575,
    0x3f7e_b898,
    0,
    0xbf7e_bd81,
    0,
    0,
    0x3f80_0000,
    0x4044_dd2f,
    0,
    0,
    0,
    0x3f80_0000,
];
const ROTATED_ZERO_PIVOT: [u32; 16] = [
    0x3f7e_b898,
    0x3dcc_7575,
    0,
    0x4001_47ae,
    0xbdcc_7575,
    0x3f7e_b898,
    0,
    0xbf85_1eb8,
    0,
    0,
    0x3f80_0000,
    0x4044_dd2f,
    0,
    0,
    0,
    0x3f80_0000,
];

fn make_row(node: u32, rotate: bool, zero_pivot: bool, deadline: u32) -> [u8; 0x88] {
    let mut row = [0; 0x88];
    for (offset, value) in [
        (0, 0x4475_0000),
        (8, 0x3ba3_d70a),
        (0x14, 0x3f80_0000),
        (0x64, node),
        (0x6c, deadline),
        (0x7c, 0x3a83_126f),
        (0x80, 0xbb03_126f),
        (0x84, 0x3b83_126f),
    ] {
        put(&mut row, offset, value);
    }
    if !zero_pivot {
        for (offset, value) in [
            (0x18, 0x3f00_0000),
            (0x1c, 0xbf80_0000),
            (0x20, 0x3e80_0000),
        ] {
            put(&mut row, offset, value);
        }
    }
    for (i, value) in IDENTITY.into_iter().enumerate() {
        put(&mut row, 0x24 + 4 * i, value);
    }
    for (offset, value) in [
        (0x30, 0x4000_0000),
        (0x40, 0xbf80_0000),
        (0x50, 0x4040_0000),
    ] {
        put(&mut row, offset, value);
    }
    row[0x68] = u8::from(rotate);
    row[0x69..0x6c].fill(0xe4);
    row
}

struct Host {
    queue: DetachedQueue<0x88>,
    flags: [u32; 6],
    deadline: u32,
    extension: u32,
    hit: u32,
    before_test: u32,
    after_query: u32,
    carry_tail: bool,
    calls: Vec<&'static str>,
    matrices: Vec<[u32; 16]>,
}

impl Host {
    fn new(rows: Vec<[u8; 0x88]>, count: u32) -> Self {
        Self {
            queue: DetachedQueue::from_slots(0, count, rows).unwrap(),
            flags: [0, 0x40, 0x40, 0, 0, 0x40],
            deadline: 0x3f80_0000,
            extension: 25,
            hit: 0,
            before_test: 0,
            after_query: 0,
            carry_tail: false,
            calls: Vec::new(),
            matrices: Vec::new(),
        }
    }
}

impl DetachedTickHost for Host {
    type Error = ();
    fn queue(&mut self) -> &mut DetachedQueue<0x88> {
        &mut self.queue
    }
    fn extent(
        &mut self,
        mode: u32,
        out: &mut [u32; 4],
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<(), ()> {
        self.calls.push("extent");
        assert_eq!((mode, *out), (2, [0; 4]));
        out[3] = 0x3f80_0000;
        Ok(())
    }
    fn gravity_ptr(&mut self, _: &mut DetachedArithmetic<'_>) -> Result<u32, ()> {
        self.calls.push("gravity");
        Ok(7)
    }
    fn read_scalar(&mut self, address: u32) -> Result<u32, ()> {
        assert_eq!(address, 7);
        Ok(0x4120_0000)
    }
    fn publish(
        &mut self,
        _: u32,
        mode: u32,
        matrix: &[u32; 16],
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<(), ()> {
        assert_eq!(mode, 2);
        self.calls.push("publish");
        self.matrices.push(*matrix);
        Ok(())
    }
    fn scene(&mut self, _: &mut DetachedArithmetic<'_>) -> Result<u32, ()> {
        self.calls.push("scene");
        Ok(123)
    }
    fn collider(
        &mut self,
        scene: u32,
        _: u32,
        mode: u32,
        out: &mut [u32; 4],
        options: &[u32; 4],
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<(), ()> {
        self.calls.push("collider");
        assert_eq!(
            (scene, mode, *out, *options),
            (123, 2, [0; 4], [0xfff, 0, 0, 1])
        );
        if self.before_test != 0 {
            put(
                self.queue.active_row_mut(0).unwrap(),
                0x6c,
                self.before_test,
            );
        }
        *out = HIT_POINT;
        Ok(())
    }
    fn query(
        &mut self,
        selector: u32,
        point: &[u32; 4],
        request: &[u32; 8],
        reply: &mut SupportReply,
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<u32, ()> {
        self.calls.push("query");
        assert_eq!(
            (selector, *point, *request),
            (2, HIT_POINT, [0xa, 0, 0, 0, 0, 8, 0, 0])
        );
        assert_eq!(reply.key, [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX]);
        if self.carry_tail {
            if reply.hit[0].is_none() {
                reply.hit = [Some(11), Some(22), Some(33)];
                reply.distance = Some(44);
            } else {
                assert_eq!(reply.hit, [Some(11), Some(22), Some(33)]);
                assert_eq!(reply.distance, Some(44));
            }
        }
        if self.after_query != 0 {
            put(
                self.queue.active_row_mut(0).unwrap(),
                0x6c,
                self.after_query,
            );
        }
        if self.hit != 0 {
            reply.hit[2] = Some(self.hit);
        }
        Ok(u32::from(self.hit != 0))
    }
    fn provider_flags(&mut self, node: u32) -> Result<u32, ()> {
        Ok(self.flags[node as usize])
    }
    fn set_provider_flags(&mut self, node: u32, flags: u32) -> Result<(), ()> {
        self.flags[node as usize] = flags;
        Ok(())
    }
    fn cascade(
        &mut self,
        first: u32,
        second: u32,
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<(), ()> {
        self.calls.push("cascade");
        assert_eq!((first, second), (0, 1));
        Ok(())
    }
    fn owner_deadline(&mut self) -> u32 {
        self.deadline
    }
    fn set_owner_deadline(&mut self, value: u32) {
        self.deadline = value;
    }
    fn extension(&mut self) -> u32 {
        self.extension
    }
}

fn run(host: &mut Host) -> (X87Stack, u32, u32) {
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut length_cell = 0;
    advance_detached_13180(
        host,
        NOW,
        &mut DetachedArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            length_cell: &mut length_cell,
        },
    )
    .unwrap();
    (stack, mxcsr, length_cell)
}

const EMPTY_ST: [&str; 9] = [
    "00000000000000000000",
    "00000000000000000080",
    "0000000000000080ffbf",
    "00000000004523c1ff7f",
    "0000000000000080ff3f",
    "0000000000000080ff3f",
    "00000000000000800040",
    "00000000000000c00040",
    "0000000000000080ff7f",
];
const ROW_ST: [&str; 2] = [
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000bd7a3f93f00000000000bd7a3fabf0000000000000080ff3f",
    "0000000000000000000000000000000000000000000000000000000000000000000000000080fb3f00000000000000a8ff3f00000000000bd7a3f93f00000000000bd7a3fabf0000000000000080ff3f",
];

#[test]
fn empty_native_tail_vectors() {
    for (index, (old, extension, expected, status)) in [
        (0, u32::MAX, 0, 0x4000),
        (0x8000_0000, u32::MAX, 0x8000_0000, 0x4000),
        (0xbf80_0000, u32::MAX, 0xbf80_0000, 0x0100),
        (0x7fc1_2345, u32::MAX, 0x7fc1_2345, 0x4501),
        (0x3f80_0000, u32::MAX, 0x4f80_0000, 0x0120),
        (0x3f80_0000, 2, 0x4000_0000, 0x0100),
        (0x4000_0000, 2, 0x4000_0000, 0x4000),
        (0x4040_0000, 2, 0x4040_0000, 0),
        (0x7f80_0000, u32::MAX, 0x7f80_0000, 0x0020),
    ]
    .into_iter()
    .enumerate()
    {
        let mut host = Host::new(vec![], 0);
        host.deadline = old;
        host.extension = extension;
        let (fp, mxcsr, cell) = run(&mut host);
        assert_eq!(
            (host.deadline, fp.status, mxcsr, cell),
            (expected, status, 0x1f80, 0),
            "old={old:08x}"
        );
        assert_eq!(
            fp,
            native_stack(status, &format!("{}{}", "0".repeat(140), EMPTY_ST[index]))
        );
        assert_eq!(host.calls, ["extent", "gravity"]);
    }
}

#[test]
fn populated_native_vectors() {
    // Rotation, zero pivot, deadline, hit, collider rewrite, query rewrite,
    // expected count, tail, status and number of native callbacks.
    for (rotate, zero, deadline, hit, before, after, count, tail, sw, calls) in [
        (false, false, DEADLINE, 0, 0, 0, 1, 0x44fd_2000, 0x0120, 6),
        (
            true,
            false,
            DEADLINE,
            0x3f80_0000,
            0,
            0,
            1,
            0x44fd_2000,
            0x0120,
            6,
        ),
        (
            true,
            false,
            DEADLINE,
            0x4040_0000,
            0,
            0,
            0,
            0x41c8_0000,
            0x0120,
            6,
        ),
        (false, false, NOW, 0, 0, 0, 0, 0x41c8_0000, 0x0120, 5),
        (false, false, DEADLINE, 0, NOW, 0, 0, 0x41c8_0000, 0x0120, 5),
        (
            false,
            false,
            DEADLINE,
            0,
            0,
            0x44bb_8000,
            1,
            0x44be_a000,
            0x0120,
            6,
        ),
        (
            true,
            true,
            DEADLINE,
            0x4000_0000,
            0,
            0,
            1,
            0x44fd_2000,
            0x0120,
            6,
        ),
        (
            false,
            false,
            DEADLINE,
            0x7fc1_2345,
            0,
            0,
            0,
            0x41c8_0000,
            0x0121,
            6,
        ),
        (
            false,
            false,
            0x7fc1_2345,
            0,
            0,
            0,
            0,
            0x41c8_0000,
            0x0121,
            5,
        ),
    ] {
        let initial = make_row(1, rotate, zero, deadline);
        let spare = [0xe4; 0x88];
        let mut host = Host::new(vec![initial, spare], 1);
        host.hit = hit;
        host.before_test = before;
        host.after_query = after;
        let (fp, mxcsr, cell) = run(&mut host);
        assert_eq!(fp, native_stack(sw, ROW_ST[usize::from(rotate && !zero)]));
        let mut expected = initial;
        put(&mut expected, 0, NOW);
        if rotate {
            put(&mut expected, 4, 0x3dcc_cccc);
        }
        for (offset, value) in [
            (0x70, 0xbd23_d70b),
            (0x74, 0x3d9b_a5e4),
            (0x78, 0x3b79_096c),
            (0x84, 0x3b79_096c),
        ] {
            put(&mut expected, offset, value);
        }
        // X/Y displacement and vertical velocity have independent stores.
        put(&mut expected, 0x70, 0x3ca3_d70b);
        put(&mut expected, 0x74, 0xbd23_d70b);
        put(&mut expected, 0x78, 0x3d9b_a5e4);
        if before != 0 {
            put(&mut expected, 0x6c, before);
        }
        if after != 0 {
            put(&mut expected, 0x6c, after);
        }
        assert_eq!(
            host.queue.rows[0].bytes, expected,
            "rotate={rotate} zero={zero} hit={hit:08x}"
        );
        assert_eq!(host.queue.rows[1].bytes, spare);
        assert_eq!(
            host.matrices,
            [if rotate {
                if zero {
                    ROTATED_ZERO_PIVOT
                } else {
                    ROTATED
                }
            } else {
                PUBLISHED
            }]
        );
        assert_eq!(
            (host.queue.count(), host.deadline, host.flags[1]),
            (count, tail, if count == 0 { 0x100 } else { 0x40 })
        );
        assert_eq!(
            (fp.status, fp.tags, mxcsr, cell, host.calls.len()),
            (
                sw,
                0xffff,
                if rotate { 0x1fa0 } else { 0x1f80 },
                0,
                calls + usize::from(count == 0)
            )
        );
    }
}

#[test]
fn reverse_pair_and_reply_tail_lifetime() {
    for carry in [false, true] {
        let first = make_row(1, false, false, if carry { DEADLINE } else { NOW });
        let second = make_row(2, false, false, DEADLINE);
        let spare = [0xe4; 0x88];
        let mut host = Host::new(vec![first, second, spare], 2);
        host.carry_tail = carry;
        run(&mut host);
        assert_eq!(host.queue.count(), if carry { 2 } else { 1 });
        assert_eq!(
            word(&host.queue.rows[if carry { 1 } else { 0 }].bytes, 0x64),
            2
        );
        assert_eq!(host.queue.rows[2].bytes, spare);
        if !carry {
            assert_eq!(host.queue.rows[0].bytes, host.queue.rows[1].bytes);
            assert_eq!(host.flags[1], 0x100);
            assert_eq!(host.calls.last(), Some(&"cascade"));
        }
    }
}

fn native_stack(status: u16, raw: &str) -> X87Stack {
    assert_eq!(raw.len(), 160);
    X87Stack {
        status,
        tags: 0xffff,
        st: std::array::from_fn(|register| {
            std::array::from_fn(|byte| {
                let start = 2 * (10 * register + byte);
                u8::from_str_radix(&raw[start..start + 2], 16).unwrap()
            })
        }),
    }
}

fn native_row(words: [u32; 34]) -> [u8; 0x88] {
    let mut row = [0; 0x88];
    for (i, value) in words.into_iter().enumerate() {
        put(&mut row, 4 * i, value);
    }
    // Native 102a0 does not initialize the three padding bytes.
    row[0x69..0x6c].fill(0xe4);
    row
}

#[test]
fn native_pose_after_impulse_two_ticks() {
    // Class 4, kind 2, node 5, force 5, mass 1. The initial mode-2
    // matrix is the recorded node-5 world pose. All words and FP states
    // come from the same native 102a0 -> 13180 -> 13180 invocation.
    let row = native_row([
        0x44750000, 0x00000000, 0x3c23d70a, 0x00000000, 0xbf4cd395, 0x3f199eb0, 0xc3d03e36,
        0xc432ce01, 0x400f3b48, 0xbe7f79ce, 0x3f77105c, 0x3da325d6, 0x43d13e36, 0xbf77e5a6,
        0xbe7df144, 0xbce80bb8, 0x44338e01, 0xbbf874a9, 0xbdac7508, 0x3f7f1534, 0x3fe18970,
        0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x00000005, 0x00000001, 0x4578c000,
        0x00000000, 0x00000000, 0x00000000, 0x3c368ccd, 0x3c88e999, 0x3cb68ccd,
    ]);
    let mut host = Host::new(vec![row, [0xe4; 0x88]], 1);
    host.deadline = 0;
    host.extension = 0;
    host.hit = 0x3f80_0000;
    let mut stack = native_stack(0x0020, "00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000363ed10740000000000000c0f80a4000000000000ad7a3f83f");
    let mut mxcsr = 0x1fa0;
    let mut length_cell = 0x3ebe_2e4b;
    let mut fp = DetachedArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        length_cell: &mut length_cell,
    };
    advance_detached_13180(&mut host, NOW, &mut fp).unwrap();
    assert_eq!(
        host.queue.rows[0].bytes,
        native_row([
            0x447a0000, 0x3e4ccccc, 0x3c23d70a, 0x00000000, 0xbf4cd395, 0x3f199eb0, 0xc3d03e36,
            0xc432ce01, 0x400f3b48, 0xbe7f79ce, 0x3f77105c, 0x3da325d6, 0x43d13e36, 0xbf77e5a6,
            0xbe7df144, 0xbce80bb8, 0x44338e01, 0xbbf874a9, 0xbdac7508, 0x3f7f1534, 0x3fe18970,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x00000005, 0x00000001, 0x4578c000,
            0x3e643000, 0x3eab23ff, 0x3ee223b7, 0x3c368ccd, 0x3c88e999, 0x3cb4e95f
        ])
    );
    assert_eq!(
        host.matrices[0],
        [
            0xbebe9530, 0x3f6d7b27, 0x3cf3b930, 0x43aa769d, 0xbf6a3bae, 0xbeb90734, 0xbe37d2fc,
            0x44250156, 0xbe1f846f, 0xbdc099c9, 0x3f7bb9be, 0xc2850bf9, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000
        ]
    );
    assert_eq!(*fp.stack, native_stack(0x4020, "00000000000000000000000000000000000000000000000000000000000000000000009046a001400000000000b93ca7124000000000000030e4fc3f0000000000ff23abfd3f00000000000000000000"));
    assert_eq!((host.queue.count(), host.flags[5]), (1, 0x40));
    assert_eq!((*fp.mxcsr, *fp.length_cell), (0x1fa0, 0x3ebe_2e4b));
    advance_detached_13180(&mut host, 0x4578_c000, &mut fp).unwrap();
    assert_eq!(
        host.queue.rows[0].bytes,
        native_row([
            0x4578c000, 0x41f00000, 0x3c23d70a, 0x00000000, 0xbf4cd395, 0x3f199eb0, 0xc3d03e36,
            0xc432ce01, 0x400f3b48, 0xbe7f79ce, 0x3f77105c, 0x3da325d6, 0x43d13e36, 0xbf77e5a6,
            0xbe7df144, 0xbce80bb8, 0x44338e01, 0xbbf874a9, 0xbdac7508, 0x3f7f1534, 0x3fe18970,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x00000005, 0x00000001, 0x4578c000,
            0x4205b420, 0x42488e2f, 0xc1b46ae8, 0x3c368ccd, 0x3c88e999, 0xbbfcd710
        ])
    );
    assert_eq!(
        host.matrices[1],
        [
            0x3f18c450, 0x3f496857, 0xbe21ed30, 0x4429554d, 0xbea31d32, 0x3ed38a7a, 0x3f5a6c61,
            0x44bcbbfd, 0x3f3c91e4, 0xbeead7a2, 0x3efe873e, 0x41b38950, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000
        ]
    );
    assert_eq!(*fp.stack, native_stack(0x4020, "00000000000000000000000000000000000000000000000000000000000000000000009046a001400000000000b93ca712400000000000f0cf8404400000000000e737c7044000000000000000000000"));
    assert_eq!((host.queue.count(), host.flags[5]), (0, 0x100));
    assert_eq!((*fp.mxcsr, *fp.length_cell), (0x1fa0, 0x3ebe_2e4b));
    assert_eq!(host.queue.rows[1].bytes, [0xe4; 0x88]);
}
