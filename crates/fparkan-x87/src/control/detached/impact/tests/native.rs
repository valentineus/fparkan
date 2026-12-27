use super::*;

const INPUT: usize = (10 + 14 + 16 + 55 + 120) * 4;
const OUTPUT: usize = (8 + 16 + 55 + 34) * 4 + 80;

fn read(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|i| read(bytes, at + 4 * i))
}

fn write(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

struct NativeHost {
    enabled: u32,
    class: u32,
    clock: u32,
    duration: u32,
    kind: u32,
    damage: [u32; 14],
    matrix: [u32; 16],
    rows: [[u32; 11]; 5],
    bounds: [[u32; 24]; 5],
    mutation: u32,
    mutation_value: u32,
    queue: DetachedQueue<0x88>,
    events: [u32; 16],
    event_count: usize,
}

impl NativeHost {
    fn event(&mut self, value: u32) {
        self.events[self.event_count] = value;
        self.event_count += 1;
    }
    fn index(address: u32) -> (usize, usize) {
        let offset = (address - BASE) as usize;
        (offset / 0x2c, (offset % 0x2c) / 4)
    }
}

impl ImpactHost for NativeHost {
    type Error = ();
    fn enabled(&mut self) -> u8 {
        self.enabled as u8
    }
    fn owner_class(&mut self) -> u32 {
        self.class
    }
    fn clock(&mut self) -> Result<u32, ()> {
        Ok(self.clock)
    }
    fn duration(&mut self) -> u32 {
        self.duration
    }
    fn provider_base(&mut self) -> u32 {
        BASE
    }
    fn provider_count(&mut self) -> u32 {
        5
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
        self.event(1);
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
        self.event(0x200 | ordinal);
        if self.mutation & 4 != 0 && ordinal == 2 {
            self.rows[2][8] = self.mutation_value;
        }
        Ok(self.bounds[ordinal as usize])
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
        self.event(0x300 | ordinal);
        if self.mutation & 1 != 0 {
            self.kind ^= 3;
        }
        if self.mutation & 2 != 0 {
            self.damage[7] = self.mutation_value;
        }
        if self.mutation & 8 != 0 {
            self.rows[ordinal as usize][10] |= 0x8000_0000;
        }
        Ok(self.matrix)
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
        assert_eq!((mesh, mode, mask), (0x2200, 0x100, 4));
        self.event(0x400 | ordinal);
        Ok(())
    }
}

fn run_packet(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), INPUT + OUTPUT);
    let header = words::<10>(packet, 0);
    let damage = words(packet, 40);
    let matrix = words(packet, 40 + 14 * 4);
    let rows = std::array::from_fn(|i| words(packet, 40 + (14 + 16 + i * 11) * 4));
    let bounds = std::array::from_fn(|i| words(packet, 40 + (14 + 16 + 55 + i * 24) * 4));
    let mut host = NativeHost {
        enabled: header[0],
        class: header[1],
        kind: header[3],
        clock: header[4],
        duration: header[5],
        mutation: header[8],
        mutation_value: header[9],
        damage,
        matrix,
        rows,
        bounds,
        queue: DetachedQueue::from_slots(0, 0, vec![[0; 0x88]; 2]).unwrap(),
        events: [0; 16],
        event_count: 0,
    };
    let mut stack = X87Stack::EMPTY;
    if header[8] & 0x200 != 0 {
        stack.fld_m32(ONE);
        stack.fld_m32(0xc020_0000);
    }
    let mut mxcsr = header[6];
    let mut cell = header[7];
    let mut fp = DetachedArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        length_cell: &mut cell,
    };
    let subtree = if header[8] & 0x100 != 0 {
        Some(subtree_10760(&mut host, header[2], &mut fp).unwrap())
    } else {
        detach_102a0(&mut host, header[2], 0x3000, &mut fp).unwrap();
        None
    };
    let output = &mut packet[INPUT..];
    output.fill(0);
    let header = [
        host.queue.count(),
        host.queue.capacity(),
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
        .chain(host.rows.into_iter().flatten())
        .enumerate()
    {
        write(output, i * 4, value);
    }
    let at = (8 + 16 + 55) * 4;
    if let Some((bounds, mass)) = subtree {
        for (i, value) in bounds.into_iter().chain([mass]).enumerate() {
            write(output, at + 4 * i, value);
        }
    } else if let Some(row) = host.queue.active_row(0) {
        output[at..at + 0x88].copy_from_slice(row);
        output[at + 0x69..at + 0x6c].fill(0);
    }
    let at = at + 0x88;
    let top = usize::from((stack.status >> 11) & 7);
    for (i, register) in stack.st.into_iter().enumerate() {
        let start = at + 10 * ((i + top) & 7);
        output[start..start + 10].copy_from_slice(&register);
    }
    0
}

fn next(seed: &mut u32) -> u32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    *seed
}

fn scalar(seed: &mut u32, special: bool) -> u32 {
    const FINITE: [u32; 12] = [
        0,
        0x8000_0000,
        ONE,
        0xbf80_0000,
        0x3f00_0000,
        0x4000_0000,
        0x4040_0000,
        0xc040_0000,
        0x38d1_b717,
        0x3727_c5ac,
        0x3c23_d70a,
        0x3cf5_c28f,
    ];
    const SPECIAL: [u32; 6] = [
        1,
        0x8000_0001,
        0x7f80_0000,
        0xff80_0000,
        0x7fc0_1234,
        0x7f80_1234,
    ];
    let value = next(seed) as usize;
    if special && value % 5 == 0 {
        SPECIAL[(value / 5) % SPECIAL.len()]
    } else {
        FINITE[value % FINITE.len()]
    }
}

fn packet(seed: u32, ordinal: u32, kind: u32, mutation: u32, variant: u32) -> Vec<u8> {
    let mut random = seed.wrapping_add(0x9e37_79b9);
    let mut words = vec![0; INPUT / 4];
    words[..10].copy_from_slice(&[
        1,
        4,
        ordinal,
        kind,
        0x4475_0000,
        0x453b_8000,
        0x1f80,
        0,
        mutation,
        scalar(&mut random, variant == 3),
    ]);
    for i in 0..14 {
        words[10 + i] = scalar(&mut random, variant == 3);
    }
    words[10 + 13] = if variant == 4 {
        [0, 0x3727_c5ac, 0x38d1_b717, 0x3cf5_c28f][seed as usize % 4]
    } else {
        scalar(&mut random, variant == 3)
    };
    let matrix_at = 10 + 14;
    words[matrix_at..matrix_at + 16].copy_from_slice(&IDENTITY);
    for i in [3, 7, 11] {
        words[matrix_at + i] = scalar(&mut random, variant == 3);
    }
    let rows_at = matrix_at + 16;
    for i in 0..5 {
        words[rows_at + i * 11 + 1] = match i {
            0 => u32::MAX,
            1 => 0,
            2 => 1,
            3 => 2,
            _ => 1,
        };
        words[rows_at + i * 11 + 8] = scalar(&mut random, variant == 3);
        words[rows_at + i * 11 + 10] = if i > 2 && next(&mut random) & 1 != 0 {
            0x10
        } else {
            0
        };
    }
    let bounds_at = rows_at + 55;
    for i in 0..5 {
        let common = scalar(&mut random, false);
        for corner in 0..8 {
            for axis in 0..3 {
                words[bounds_at + i * 24 + corner * 3 + axis] = if variant == 2 {
                    common
                } else {
                    scalar(&mut random, variant == 3)
                };
            }
        }
    }
    let mut packet = Vec::with_capacity(INPUT + OUTPUT);
    for word in words {
        packet.extend_from_slice(&word.to_le_bytes());
    }
    packet.resize(INPUT + OUTPUT, 0);
    packet
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let executable =
        std::env::var_os("FPARKAN_CONTROL_DETACHED_IMPACT_ORACLE").expect("oracle executable");
    let dll = std::env::var_os("FPARKAN_CONTROL_DLL").expect("Control.dll path");
    let mut command = std::process::Command::new(executable);
    command.arg(dll);
    crate::oracle::standalone_results(command, INPUT, OUTPUT, inputs)
}

#[test]
#[ignore = "requires the GOG Control.dll and the x86 detached impact oracle"]
fn native_129d0_motion_initializer() {
    let executable =
        std::env::var_os("FPARKAN_CONTROL_DETACHED_IMPACT_ORACLE").expect("oracle executable");
    let dll = std::env::var_os("FPARKAN_CONTROL_DLL").expect("Control.dll path");
    let mut command = std::process::Command::new(executable);
    command.arg(dll).arg("--motion-init");
    let inputs: Vec<_> = (0..260_u32)
        .map(|seed| {
            let mut state = seed;
            let mut packet = vec![0; 0x90 + 0x94];
            for byte in &mut packet[..0x90] {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *byte = if seed < 2 {
                    seed as u8 * 0xff
                } else {
                    (state >> 24) as u8
                };
            }
            packet
        })
        .collect();
    let results = crate::oracle::standalone_results(command, 0x90, 0x94, &inputs);
    for (case, (mut actual, (_, expected))) in inputs.into_iter().zip(results).enumerate() {
        let (request, response) = actual.split_at_mut(0x90);
        response[..0x90].copy_from_slice(request);
        let row: &mut [u8; 0x88] = (&mut response[4..0x8c]).try_into().unwrap();
        let address = row.as_ptr();
        let returned = initialize_motion_129d0(row).as_ptr();
        write(response, 0x90, u32::from(returned == address));
        assert_eq!(actual, expected, "Control.dll 0x129d0 case {case}");
    }
}

fn check_tree_and_mutating_callbacks(mode: u32) {
    let mut inputs = Vec::new();
    for variant in 0..6 {
        for ordinal in 1..=4 {
            for kind in 0..=3 {
                for mutation in 0..16 {
                    inputs.push(packet(
                        19 + mutation,
                        ordinal,
                        kind,
                        mutation | mode,
                        variant,
                    ));
                }
            }
        }
    }
    let results = original(&inputs);
    for (i, (mut input, (_, expected))) in inputs.into_iter().zip(results).enumerate() {
        run_packet(&mut input);
        if let Some(offset) = input[INPUT..]
            .iter()
            .zip(&expected[INPUT..])
            .position(|(a, b)| a != b)
        {
            panic!(
                "case {i}, output byte {offset:#x}: Rust {:02x}, native {:02x}",
                input[INPUT + offset],
                expected[INPUT + offset]
            );
        }
    }
}

#[test]
#[ignore = "requires the GOG Control.dll and the x86 detached impact oracle"]
fn native_102a0_tree_and_mutating_callbacks() {
    check_tree_and_mutating_callbacks(0);
}

#[test]
#[ignore = "requires the GOG Control.dll and the x86 detached impact oracle"]
fn native_10760_tree_and_mutating_callbacks() {
    check_tree_and_mutating_callbacks(0x100);
}

#[test]
#[ignore = "requires the GOG Control.dll and the x86 detached impact oracle"]
fn native_guards_and_nonempty_float_state() {
    let mut inputs = Vec::new();
    for mode in [0, 0x100] {
        for mxcsr in [0x1f80, 0x9f80] {
            for stack in [0, 0x200] {
                for mutation in 0..16 {
                    let mut input = packet(34, 1, 1, mode | stack | mutation, 3);
                    write(&mut input, 6 * 4, mxcsr);
                    inputs.push(input);
                }
            }
        }
    }
    for guard in [0, 1, 2, 4, 8, 0x10, 0x40, 0x80, 0x100, u32::MAX] {
        let mut input = packet(19, 1, 2, 0, 0);
        match guard {
            0 => write(&mut input, 0, 0),
            1 => write(&mut input, 4, 3),
            u32::MAX => write(&mut input, (10 + 14 + 16 + 11 + 1) * 4, u32::MAX),
            flags => write(&mut input, (10 + 14 + 16 + 11 + 10) * 4, flags),
        }
        inputs.push(input);
    }
    let results = original(&inputs);
    for (i, (mut input, (_, expected))) in inputs.into_iter().zip(results).enumerate() {
        run_packet(&mut input);
        assert_eq!(&input[INPUT..], &expected[INPUT..], "case {i}");
    }
}

#[test]
fn special_tree_precision_regression() {
    // Native 0x102a0. Swapping corners 5 and 6 lost the x87 precision flag.
    let mut input = packet(34, 1, 1, 15, 3);
    run_packet(&mut input);
    let output = &input[INPUT..];
    let mut expected = [0_u32; 113];
    for (index, value) in [
        (1, 2),
        (2, 0x7f),
        (3, 0x123),
        (4, 0xffff),
        (5, 0x1f81),
        (6, 0x20ca_6200),
        (7, 7),
        (8, 1),
        (9, 0x201),
        (10, 1),
        (11, 0x202),
        (12, 1),
        (13, 0x203),
        (14, 0x301),
        (25, u32::MAX),
        (32, 0x38d1_b717),
        (43, 0x4000_0000),
        (45, 0x8000_0000),
        (47, 1),
        (54, 0x4000_0000),
        (58, 2),
        (65, 0x7f80_1234),
        (69, 1),
        (76, 0x8000_0000),
        (78, 0x10),
    ] {
        expected[index] = value;
    }
    assert_eq!(words::<113>(output, 0), expected);
    let mut registers = [0_u8; 80];
    for (offset, value) in [
        (55, 0xac),
        (56, 0xc5),
        (57, 0xa7),
        (58, 0xee),
        (59, 0x3f),
        (66, 0x62),
        (67, 0xca),
        (68, 0xc1),
        (69, 0x3f),
        (76, 0x62),
        (77, 0xca),
        (78, 0xc1),
        (79, 0x3f),
    ] {
        registers[offset] = value;
    }
    assert_eq!(&output[452..], &registers);
}

#[test]
#[ignore = "requires the GOG Control.dll and the x86 detached impact oracle"]
fn native_properties() {
    use proptest::prelude::*;
    let strategy = (any::<u32>(), 1_u32..=4, 0_u32..=3, 0_u32..=15, 0_u32..=5);
    crate::property::compare(
        "Control.dll RVA 0x102a0",
        crate::property::seed(0x102a0),
        1024,
        strategy,
        |(seed, ordinal, kind, mutation, variant)| packet(seed, ordinal, kind, mutation, variant),
        original,
        run_packet,
    );
}

#[test]
#[ignore = "requires the GOG Control.dll and the x86 detached impact oracle"]
fn native_subtree_properties() {
    use proptest::prelude::*;
    let strategy = (any::<u32>(), 1_u32..=4, 0_u32..=3, 0_u32..=15, 0_u32..=5);
    crate::property::compare(
        "Control.dll RVA 0x10760",
        crate::property::seed(0x10760),
        1024,
        strategy,
        |(seed, ordinal, kind, mutation, variant)| {
            packet(seed, ordinal, kind, mutation | 0x100, variant)
        },
        original,
        run_packet,
    );
}
