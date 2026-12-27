//! Native 0x10f30 packets, using the existing 0x11220 stage fixture.

use super::Fixture;
use crate::node_amount::{
    apply_node_delta_10f30, NodeAmountContext, NodeAmountField as Row,
    NodeAmountOwnerField as Owner,
};
use crate::node_stage::update::update_stage_11220;
use fparkan_msh::set_node_type1_5750;
use fparkan_x87::X87Stack;
use std::path::Path;
use std::process::Command;

const REQUEST: usize = 236;
const RESPONSE: usize = 692;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

struct AmountFixture {
    stage: Fixture,
    owner: [u32; 9],
    mode: u32,
    replacement: [u32; 3],
    events: Vec<[u32; 4]>,
}

impl AmountFixture {
    fn row_slot(field: Row) -> usize {
        match field {
            Row::Amount => 2,
            Row::Accumulated => 4,
            Row::Ratio => 5,
            Row::Flags => 10,
        }
    }

    fn owner_slot(field: Owner) -> usize {
        match field {
            Owner::Aggregate => 0,
            Owner::Dirty => 1,
            Owner::Selector => 2,
            Owner::Flags => 3,
            Owner::Class => 4,
            Owner::Clock => 5,
            Owner::ClockOffset => 6,
            Owner::ScheduledClock => 7,
            Owner::SuppressDepletion => 8,
        }
    }
}

impl NodeAmountContext for AmountFixture {
    type Error = &'static str;
    type Row = usize;

    fn bind_row(&mut self, ordinal: u32) -> Result<usize, Self::Error> {
        (ordinal < 2).then_some(ordinal as usize).ok_or("row")
    }

    fn read_row(&mut self, row: usize, field: Row) -> Result<u32, Self::Error> {
        Ok(self.stage.providers[row][Self::row_slot(field)])
    }

    fn write_row(&mut self, row: usize, field: Row, value: u32) -> Result<(), Self::Error> {
        self.stage.providers[row][Self::row_slot(field)] = value;
        Ok(())
    }

    fn read_owner(&mut self, field: Owner) -> Result<u32, Self::Error> {
        Ok(self.owner[Self::owner_slot(field)])
    }

    fn write_owner(&mut self, field: Owner, value: u32) -> Result<(), Self::Error> {
        self.owner[Self::owner_slot(field)] = value;
        Ok(())
    }

    fn maximum(&mut self, ordinal: u32, _: &mut X87Stack) -> Result<u32, Self::Error> {
        let row = &mut self.stage.providers[ordinal as usize];
        self.events.push([0x10f82, ordinal, row[2], 0]);
        if self.mode & 1 != 0 {
            row[2] = self.replacement[0];
        }
        Ok(row[0])
    }

    fn publish(
        &mut self,
        ordinal: u32,
        ratio: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        self.events.push([0x11056, ordinal, ratio, 0]);
        set_node_type1_5750(&mut self.stage.nodes, ordinal, 0x200, ratio, stack)
            .map_err(|_| "node ratio")?;
        if self.mode & 2 != 0 {
            self.stage.providers[ordinal as usize][2] = self.replacement[1];
        }
        Ok(())
    }

    fn schedule_present(&mut self) -> Result<bool, Self::Error> {
        Ok(self.mode & 0x100 != 0)
    }

    fn schedule(&mut self, _: &mut X87Stack) -> Result<(), Self::Error> {
        self.events.push([0x110ee, self.owner[2], self.owner[7], 0]);
        if self.mode & 4 != 0 {
            self.owner[0] = self.replacement[2];
        }
        Ok(())
    }

    fn update_stage(
        &mut self,
        ordinal: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), Self::Error> {
        update_stage_11220(&mut self.stage, stack, errno, ordinal, 1)
            .map_err(|_| "stage update")?;
        self.events.extend(
            self.stage
                .services
                .events
                .drain(..)
                .map(|mark| [mark, 0, 0, 0]),
        );
        Ok(())
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let w: [u32; 21] = std::array::from_fn(|i| word(bytes, 4 * i));
    let mut stack = X87Stack {
        status: w[18] as u16,
        tags: w[19] as u16,
        st: std::array::from_fn(|i| bytes[84 + 10 * i..94 + 10 * i].try_into().unwrap()),
    };
    let mut stage = Fixture::new();
    for i in 0..2 {
        let r: [u32; 9] = std::array::from_fn(|j| word(bytes, 164 + 36 * i + 4 * j));
        let p = &mut stage.providers[i];
        p[1] = u32::MAX;
        p[2..8].copy_from_slice(&[r[0], r[1], r[2], r[3], r[4], r[5]]);
        p[9] = u32::MAX;
        p[10] = r[6];
        p[0] = r[7];
        stage.nodes[i].state.visible_stage = r[4].min(r[5] - 1);
        stage.nodes[i].state.type1_value_bits = r[8];
    }
    let mut host = AmountFixture {
        stage,
        owner: [w[3], w[4], w[5], w[6], w[7], w[8], w[9], w[10], w[11]],
        mode: w[13] | (w[12] << 8),
        replacement: [w[14], w[15], w[16]],
        events: Vec::new(),
    };
    let mut errno = w[20];
    apply_node_delta_10f30(&mut host, w[0], w[1], w[2], &mut stack, &mut errno).unwrap();
    if w[17] != 0 && host.owner[1] != 0 {
        host.update_stage(w[0], &mut stack, &mut errno).unwrap();
    }
    let out = &mut bytes[REQUEST..];
    out.fill(0);
    for (i, value) in [
        host.owner[0],
        host.owner[1],
        host.owner[2],
        host.owner[7],
        errno,
        u32::from(stack.status),
        u32::from(stack.tags),
        host.events.len() as u32,
        0,
    ]
    .into_iter()
    .enumerate()
    {
        put(out, 4 * i, value);
    }
    assert!(host.events.len() <= 32);
    for (i, event) in host.events.iter().enumerate() {
        for (j, &value) in event.iter().enumerate() {
            put(out, 36 + 16 * i + 4 * j, value);
        }
    }
    for i in 0..2 {
        let p = &host.stage.providers[i];
        let node = &host.stage.nodes[i].state;
        for (j, value) in [
            p[2],
            p[3],
            p[4],
            p[5],
            p[6],
            p[10],
            node.visible_stage,
            node.type1_value_bits,
        ]
        .into_iter()
        .enumerate()
        {
            put(out, 548 + 32 * i + 4 * j, value);
        }
    }
    for (dst, reg) in out[612..].chunks_exact_mut(10).zip(stack.st) {
        dst.copy_from_slice(&reg);
    }
    0
}

fn request(seed: u32, ordinal: u32, variant: u32) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    let mut x = seed;
    let mut next = || {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        x
    };
    let max0 = f32::from_bits(0x3f80_0000 | (next() & 0x017f_ffff));
    let max1 = f32::from_bits(0x3f80_0000 | (next() & 0x017f_ffff));
    let amount0 = max0 * [0.25, 0.5, 0.75, 1.0][((next() >> 16) & 3) as usize];
    let amount1 = max1 * [0.25, 0.5, 0.75, 1.0][((next() >> 16) & 3) as usize];
    let delta = match variant {
        0 => 0,
        1 => 0x8000_0000,
        2 => (-amount0).to_bits(),
        3 => (-amount1).to_bits(),
        4 => max0.to_bits(),
        5 => 0x7fc0_1234,
        6 => 0x7f80_0000,
        7 => (-max1 * 2.0).to_bits(),
        _ => (max0 * 0.125).to_bits(),
    };
    let words = [
        ordinal,
        delta,
        (next() >> 16) & 1,
        (amount0 + amount1).to_bits(),
        (next() >> 16) & 1,
        if (next() >> 16) & 3 == 0 { 0xfffe } else { 0 },
        if (next() >> 16) & 3 == 0 {
            0x1000_0000
        } else {
            0
        },
        if (next() >> 16) & 3 == 0 { 3 } else { 4 },
        next(),
        0x3f00_0000,
        0,
        (next() >> 16) & 1,
        (next() >> 16) & 1,
        (next() >> 16) & 7,
        0x3f80_0000,
        0,
        (amount0 * 0.5).to_bits(),
        (next() >> 16) & 1,
        0,
        0xffff,
        0,
    ];
    let mut words = words;
    let mut stack = X87Stack::EMPTY;
    if seed & 1 != 0 {
        stack.fld_m32(0x3fc0_0000);
    }
    if seed & 2 != 0 {
        stack.fld_m32(0xc010_0000);
        stack.status |= 0x0020;
    }
    words[18] = u32::from(stack.status);
    words[19] = u32::from(stack.tags);
    for (i, value) in words.into_iter().enumerate() {
        put(&mut bytes, 4 * i, value);
    }
    for (dst, reg) in bytes[84..164].chunks_exact_mut(10).zip(stack.st) {
        dst.copy_from_slice(&reg);
    }
    for (i, (amount, max)) in [(amount0, max0), (amount1, max1)].into_iter().enumerate() {
        let row = [
            amount.to_bits(),
            amount.to_bits(),
            0,
            0x3f00_0000,
            2,
            4,
            if i == 0 { 3 } else { 2 },
            max.to_bits(),
            0x3f00_0000,
        ];
        for (j, value) in row.into_iter().enumerate() {
            put(&mut bytes, 164 + 36 * i + 4 * j, value);
        }
    }
    bytes
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_NODE_AMOUNT_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-node-amount.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:/GOG Games/Parkan - Iron Strategy".into());
    let mut cmd = Command::new(exe);
    cmd.arg(root);
    crate::oracle::standalone_results(cmd, REQUEST, RESPONSE, inputs)
}

#[test]
fn zero_delta_preserves_owner_and_callbacks() {
    let mut bytes = request(1, 0, 0);
    run(&mut bytes);
    let out = &bytes[REQUEST..];
    assert_eq!(word(out, 28), 0);
    assert_eq!(word(out, 0), word(&bytes, 12));
}

#[test]
fn native_amount_and_recursive_depletion_vectors() {
    for (delta, total, selector, scheduled, row_amount, row_ratio, events) in [
        (0xbf80_0000, 0x4110_0000, 0, 0, 0x40a0_0000, 0x3ed5_5555, 2),
        (0xc0c0_0000, 0, 0xfffe, 0x41a4_0000, 0, 0, 24),
    ] {
        let mut bytes = request(0, 1, 0);
        let words = [
            1,
            delta,
            1,
            0x4120_0000,
            0,
            0,
            0,
            4,
            20,
            0x3f00_0000,
            0,
            0,
            1,
            0,
            0,
            0,
            0,
            1,
            0,
            0xffff,
            0,
        ];
        for (i, value) in words.into_iter().enumerate() {
            put(&mut bytes, 4 * i, value);
        }
        bytes[84..164].fill(0);
        for (i, row) in [
            [
                0x4080_0000,
                0x4080_0000,
                0,
                0x3f00_0000,
                2,
                4,
                3,
                0x4100_0000,
                0x3f00_0000,
            ],
            [
                0x40c0_0000,
                0x40c0_0000,
                0,
                0x3f00_0000,
                2,
                4,
                3,
                0x4140_0000,
                0x3f00_0000,
            ],
        ]
        .into_iter()
        .enumerate()
        {
            for (j, value) in row.into_iter().enumerate() {
                put(&mut bytes, 164 + 36 * i + 4 * j, value);
            }
        }
        run(&mut bytes);
        let out = &bytes[REQUEST..];
        assert_eq!(
            [word(out, 0), word(out, 8), word(out, 12), word(out, 28)],
            [total, selector, scheduled, events]
        );
        assert_eq!([word(out, 580), word(out, 592)], [row_amount, row_ratio]);
        assert_eq!([word(out, 36), word(out, 40)], [0x10f82, 1]);
        assert_eq!([word(out, 52), word(out, 56)], [0x11056, 1]);
    }
}

#[test]
#[ignore = "requires the SHA-checked x86 Control/AniMesh oracle"]
fn fixed_matches_original() {
    let inputs: Vec<_> = (0..9)
        .flat_map(|variant| (0..2).map(move |ordinal| request(17, ordinal, variant)))
        .collect();
    for (i, (input, (_, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        let mut actual = input.clone();
        run(&mut actual);
        if let Some(at) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "0x10f30 case {i}, byte {at:#x}: Rust {:02x}, DLL {:02x}",
                actual[at], expected[at]
            );
        }
    }
}

#[test]
#[ignore = "requires the SHA-checked x86 Control/AniMesh oracle"]
fn generated_matches_original() {
    use proptest::prelude::*;
    crate::property::compare(
        "Control.dll RVA 0x10f30 and 0x11220",
        crate::property::seed(0x10f30),
        1024,
        (any::<u32>(), 0_u32..2, 0_u32..9),
        |(seed, ordinal, variant)| request(seed, ordinal, variant),
        original,
        run,
    );
}

mod game_vectors;
