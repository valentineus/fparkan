use super::*;

const REQUEST: usize = 480;
const RESPONSE: usize = 708;

fn read(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn write(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

#[derive(Clone, Copy)]
struct Feedback {
    query: u32,
    hit: u32,
    mask: u32,
    collider_deadline: u32,
    query_deadline: u32,
}

struct NativeHost {
    queue: DetachedQueue<0x88>,
    feedback: [Feedback; 2],
    flags: [u32; 3],
    deadline: u32,
    extension: u32,
    gravity: u32,
    current: u32,
    events: [u32; 10],
    event_count: usize,
    matrices: [[u32; 16]; 2],
    previous: Option<([Option<u32>; 3], Option<u32>)>,
}

impl NativeHost {
    fn event(&mut self, code: u32) {
        self.events[self.event_count] = code;
        self.event_count += 1;
    }

    fn override_deadline(&mut self, bit: u32, value: u32) {
        if self.feedback[self.current as usize - 1].mask & bit != 0 {
            put(
                self.queue.active_row_mut(self.current - 1).unwrap(),
                0x6c,
                value,
            );
        }
    }
}

impl DetachedTickHost for NativeHost {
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
        assert_eq!((mode, *out), (2, [0; 4]));
        self.event(1);
        out[3] = 0x3f80_0000;
        Ok(())
    }
    fn gravity_ptr(&mut self, _: &mut DetachedArithmetic<'_>) -> Result<u32, ()> {
        self.event(2);
        Ok(1)
    }
    fn read_scalar(&mut self, address: u32) -> Result<u32, ()> {
        assert_eq!(address, 1);
        Ok(self.gravity)
    }
    fn publish(
        &mut self,
        node: u32,
        mode: u32,
        matrix: &[u32; 16],
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<(), ()> {
        assert_eq!(mode, 2);
        self.current = node;
        self.event(0x100 | node);
        self.matrices[node as usize - 1] = *matrix;
        Ok(())
    }
    fn scene(&mut self, _: &mut DetachedArithmetic<'_>) -> Result<u32, ()> {
        self.event(0x200 | self.current);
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
    ) -> Result<(), ()> {
        assert_eq!(
            (scene, node, mode, *out, *options),
            (1, self.current, 2, [0; 4], [0xfff, 0, 0, 1])
        );
        self.event(0x300 | node);
        let value = self.feedback[node as usize - 1].collider_deadline;
        self.override_deadline(1, value);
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
        assert_eq!(
            (selector, *point, *request, reply.key),
            (
                2,
                HIT_POINT,
                [0xa, 0, 0, 0, 0, 8, 0, 0],
                [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX]
            )
        );
        if let Some(previous) = self.previous {
            assert_eq!((reply.hit, reply.distance), previous);
        }
        self.event(0x400 | self.current);
        let feedback = self.feedback[self.current as usize - 1];
        self.override_deadline(2, feedback.query_deadline);
        reply.hit = [Some(0x1020_3040), Some(0x5060_7080), Some(feedback.hit)];
        reply.distance = Some(0x90ab_cdef);
        self.previous = Some((reply.hit, reply.distance));
        Ok(feedback.query)
    }
    fn provider_flags(&mut self, node: u32) -> Result<u32, ()> {
        Ok(self.flags[node as usize])
    }
    fn set_provider_flags(&mut self, node: u32, flags: u32) -> Result<(), ()> {
        self.flags[node as usize] = flags;
        Ok(())
    }
    fn cascade(&mut self, a: u32, b: u32, _: &mut DetachedArithmetic<'_>) -> Result<(), ()> {
        assert_eq!((a, b), (0, 1));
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

fn run_packet(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let count = read(packet, 0);
    assert!(count <= 2);
    let feedback = std::array::from_fn(|i| {
        let at = 32 + 20 * i;
        Feedback {
            query: read(packet, at),
            hit: read(packet, at + 4),
            mask: read(packet, at + 8),
            collider_deadline: read(packet, at + 12),
            query_deadline: read(packet, at + 16),
        }
    });
    let rows: Vec<[u8; 0x88]> = (0..3)
        .map(|i| {
            packet[72 + i * 0x88..72 + (i + 1) * 0x88]
                .try_into()
                .unwrap()
        })
        .collect();
    let marker = read(packet, 4);
    let mut host = NativeHost {
        queue: DetachedQueue::from_slots(marker, count, rows).unwrap(),
        feedback,
        flags: [0x110, 0x40, 0x40],
        deadline: read(packet, 16),
        extension: read(packet, 20),
        gravity: read(packet, 12),
        current: 0,
        events: [0; 10],
        event_count: 0,
        matrices: [[0; 16]; 2],
        previous: None,
    };
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = read(packet, 24);
    let mut cell = read(packet, 28);
    advance_detached_13180(
        &mut host,
        read(packet, 8),
        &mut DetachedArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            length_cell: &mut cell,
        },
    )
    .unwrap();
    let output = &mut packet[REQUEST..];
    output.fill(0);
    let header = [
        host.queue.marker(),
        host.queue.count(),
        host.queue.capacity(),
        host.deadline,
        host.flags[0],
        host.flags[1],
        host.flags[2],
        0x007f,
        u32::from(stack.status),
        u32::from(stack.tags),
        mxcsr,
        cell,
        host.event_count as u32,
    ];
    for (i, value) in header
        .into_iter()
        .chain(host.events)
        .chain(host.matrices.into_iter().flatten())
        .enumerate()
    {
        write(output, i * 4, value);
    }
    let mut at = (13 + 10 + 32) * 4;
    for row in &host.queue.rows {
        output[at..at + 0x88].copy_from_slice(&row.bytes);
        at += 0x88;
    }
    let top = usize::from((stack.status >> 11) & 7);
    for (i, reg) in stack.st.into_iter().enumerate() {
        let start = at + 10 * ((i + top) & 7);
        output[start..start + 10].copy_from_slice(&reg);
    }
    0
}

fn oracle_command() -> std::process::Command {
    let exe =
        std::env::var_os("FPARKAN_CONTROL_DETACHED_IMPULSE_ORACLE").expect("oracle executable");
    let dll = std::env::var_os("FPARKAN_CONTROL_DLL").expect("Control.dll path");
    let mut command = std::process::Command::new(exe);
    command.arg(dll).arg("--tick-vectors");
    command
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    crate::oracle::standalone_results(oracle_command(), REQUEST, RESPONSE, inputs)
}

fn next(state: &mut u32) -> u32 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *state
}

fn number(state: &mut u32) -> u32 {
    let n = next(state);
    const SPECIAL: [u32; 12] = [
        0,
        0x8000_0000,
        1,
        0x8000_0001,
        0x0080_0000,
        0x3f80_0000,
        0xbf80_0000,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0x7f81_2345,
        0x3586_37bd,
    ];
    if n & 3 == 0 {
        SPECIAL[(n as usize >> 8) % SPECIAL.len()]
    } else {
        // Finite values spanning small and large rotations and translations.
        (n & 0x807f_ffff) | ((112 + (n >> 24) % 31) << 23)
    }
}

fn deadline(now: u32, state: &mut u32) -> u32 {
    match next(state) % 6 {
        0 => now,
        1 if f32::from_bits(now).is_finite() => (f32::from_bits(now) - 1.0).to_bits(),
        2 if f32::from_bits(now).is_finite() => (f32::from_bits(now) + 1.0).to_bits(),
        _ => number(state),
    }
}

fn request(
    count: u32,
    seed: u32,
    clock: u32,
    rotation: u32,
    pivot: u32,
    feedback_mode: u32,
) -> Vec<u8> {
    let mut state = seed;
    let mut packet = vec![0; REQUEST + RESPONSE];
    let now = match clock {
        0 => 0,
        1 => NOW,
        2 => 0x4578_c000,
        3 => 0x8000_0000,
        4 => 0x7fc1_2345,
        _ => 0x7f80_0000,
    };
    let csr = [0x1f80, 0x1fa0, 0x3f80, 0x5f80, 0x7f80, 0x9fc0][seed as usize % 6];
    for (i, v) in [
        count,
        seed,
        now,
        number(&mut state),
        deadline(now, &mut state),
        next(&mut state),
        csr,
        next(&mut state),
    ]
    .into_iter()
    .enumerate()
    {
        write(&mut packet, 4 * i, v);
    }
    for i in 0..2 {
        let at = 32 + 20 * i;
        let query = [0, 1, 2, 0x8000_0000][(next(&mut state) as usize >> 16) % 4];
        let mask = (feedback_mode + i as u32) & 3;
        for (j, v) in [
            query,
            number(&mut state),
            mask,
            deadline(now, &mut state),
            deadline(now, &mut state),
        ]
        .into_iter()
        .enumerate()
        {
            write(&mut packet, at + 4 * j, v);
        }
    }
    for i in 0..3 {
        let at = 72 + i * 0x88;
        for byte in &mut packet[at..at + 0x88] {
            *byte = (next(&mut state) >> 24) as u8;
        }
        if i == 2 {
            continue;
        }
        let row = &mut packet[at..at + 0x88];
        let elapsed = (next(&mut state) % 4096) as f32;
        let time = if f32::from_bits(now).is_finite() {
            (f32::from_bits(now) - elapsed).to_bits()
        } else {
            number(&mut state)
        };
        write(row, 0, time);
        write(row, 4, number(&mut state));
        write(row, 8, number(&mut state));
        for off in (0x0c..0x18).step_by(4) {
            write(row, off, number(&mut state));
        }
        for (j, off) in (0x18..0x24).step_by(4).enumerate() {
            let v = match pivot {
                0 => 0,
                1 => [0x3f00_0000, 0xbf80_0000, 0x3e80_0000][j],
                _ => number(&mut state),
            };
            write(row, off, v);
        }
        for off in (0x24..0x64).step_by(4) {
            write(row, off, number(&mut state));
        }
        write(row, 0x64, i as u32 + 1);
        row[0x68] = match rotation {
            0 => 0,
            1 => 1,
            _ => 0xff,
        };
        write(row, 0x6c, deadline(now, &mut state));
        for off in (0x70..0x88).step_by(4) {
            write(row, off, number(&mut state));
        }
    }
    packet
}

#[test]
#[ignore = "requires the SHA-checked x86 Control.dll detached impulse oracle"]
fn fixed_matches_native() {
    let inputs: Vec<_> = (0..3)
        .flat_map(|count| {
            (0..3).flat_map(move |rotation| {
                (0..3).map(move |pivot| request(count, 0x1234_5678, 1, rotation, pivot, 2))
            })
        })
        .collect();
    for (mut input, (eax, expected)) in inputs.clone().into_iter().zip(original(&inputs)) {
        assert_eq!(run_packet(&mut input), eax);
        assert_eq!(input, expected);
    }
}

#[test]
#[ignore = "requires the SHA-checked x86 Control.dll detached impulse oracle"]
fn generated_matches_native() {
    use proptest::prelude::*;
    let strategy = (
        0_u32..=2,
        any::<u32>(),
        0_u32..=5,
        0_u32..=2,
        0_u32..=2,
        0_u32..=3,
    );
    crate::property::compare(
        "Control.dll RVA 0x13180",
        crate::property::seed(0x13180),
        1024,
        strategy,
        |(count, seed, clock, rotation, pivot, feedback)| {
            request(count, seed, clock, rotation, pivot, feedback)
        },
        original,
        run_packet,
    );
}
