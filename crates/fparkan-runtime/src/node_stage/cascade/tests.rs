use super::*;
use crate::tests::{synthetic_control_device_table_with_providers, synthetic_node_provider_row};
use crate::{
    MissionControlDeviceTableStatus, MissionControlNodeInitialMeshState,
    MissionControlNodeMeshState,
};

const REQUEST: usize = 272;
const RESPONSE: usize = 428;
const ONE: u32 = 0x3f80_0000;

fn read(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn write(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

struct RecordingTable<'a> {
    inner: TableContext<'a>,
    events: Vec<[u32; 3]>,
}

impl StageCascadeContext for RecordingTable<'_> {
    type Error = ControlResourceAccessError;

    fn count(&mut self) -> Result<u32, Self::Error> {
        self.inner.count()
    }
    fn stage(&mut self, n: u32) -> Result<u32, Self::Error> {
        self.inner.stage(n)
    }
    fn flags(&mut self, n: u32) -> Result<u32, Self::Error> {
        self.inner.flags(n)
    }
    fn parent(&mut self, n: u32) -> Result<u32, Self::Error> {
        self.inner.parent(n)
    }
    fn amount(&mut self, n: u32) -> Result<u32, Self::Error> {
        self.inner.amount(n)
    }
    fn set_flags(&mut self, n: u32, flags: u32) -> Result<(), Self::Error> {
        self.inner.set_flags(n, flags)
    }
    fn update(&mut self, n: u32, effects: u32, stack: &mut X87Stack) -> Result<(), Self::Error> {
        let previous = self.inner.stage(n)?;
        self.inner.update(n, effects, stack)?;
        let row = self.inner.row(n)?;
        if row.current_stage != previous {
            // In this corpus flag 2 suppresses the visibility callback.
            self.events
                .push([2, n, row.mesh_state.unwrap().visible_stage]);
        }
        Ok(())
    }
    fn apply_delta(&mut self, n: u32, delta: u32, _: &mut X87Stack) -> Result<(), Self::Error> {
        if let Some(publication) =
            apply_control_node_delta(self.inner.table, n, f32::from_bits(delta))?
        {
            self.events.push([1, n, publication.type1_value_bits]);
        }
        Ok(())
    }
}

fn run_packet(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let count = read(packet, 0);
    let root = read(packet, 4);
    let effects = read(packet, 8);
    let aggregate = read(packet, 12);
    assert!((1..=8).contains(&count) && root < count && effects & 0xff == 0);
    let rows = (0..count)
        .map(|n| {
            let at = 16 + 32 * n as usize;
            let [parent, amount, maximum, processed, ratio, stage, stage_count, flags] =
                std::array::from_fn::<_, 8, _>(|i| read(packet, at + 4 * i));
            let mut row = synthetic_node_provider_row(0, n as usize, ONE);
            row.source_row.max_volume = f32::from_bits(maximum);
            row.initial_amount_bits = maximum;
            row.current_amount_bits = amount;
            row.processed_amount_bits = processed;
            row.current_type1_value_bits = ratio;
            row.current_stage = stage;
            row.current_flags = Some(flags);
            row.initial_mesh_state = Some(MissionControlNodeInitialMeshState {
                parent_index: parent as i32,
                flags,
                stage_count,
            });
            row.mesh_state = Some(MissionControlNodeMeshState {
                type1_value_bits: ratio,
                visible_stage: stage.min(stage_count - 1),
            });
            row
        })
        .collect();
    let mut table = synthetic_control_device_table_with_providers(
        MissionControlDeviceTableStatus::Available(Vec::new()),
        MissionControlNodeProviderTableStatus::Available(rows),
    );
    table.node_provider_amount_bits = Some(aggregate);
    let mut ctx = RecordingTable {
        inner: TableContext {
            table: &mut table,
            mode: StageUpdate::Explicit { effects: false },
            errno: 0,
        },
        events: Vec::new(),
    };
    let mut stack = X87Stack::EMPTY;
    propagate_node_stage_11130(&mut ctx, root, effects, &mut stack).unwrap();
    let events = ctx.events;
    let output = &mut packet[REQUEST..];
    output.fill(0);
    write(output, 0, table.node_provider_amount_bits.unwrap());
    write(output, 4, u32::from(table.node_provider_dirty));
    write(output, 8, events.len() as u32);
    assert!(events.len() <= 16);
    for (i, event) in events.into_iter().enumerate() {
        for (j, value) in event.into_iter().enumerate() {
            write(output, (3 + 3 * i + j) * 4, value);
        }
    }
    let MissionControlNodeProviderTableStatus::Available(rows) = &table.node_provider_status else {
        unreachable!()
    };
    for (i, row) in rows.iter().enumerate() {
        let mesh = row.mesh_state.unwrap();
        let values = [
            row.current_amount_bits,
            row.processed_amount_bits,
            row.current_type1_value_bits,
            row.current_stage,
            row.current_flags.unwrap(),
            mesh.visible_stage,
            mesh.type1_value_bits,
        ];
        for (j, value) in values.into_iter().enumerate() {
            write(output, (51 + 7 * i + j) * 4, value);
        }
    }
    0
}

fn next(state: &mut u32) -> u32 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *state
}

// All amounts and ratios are exact dyadic values. Stage callbacks stay inside
// the supported 0x11220/0x10f30 boundary.
fn request(seed: u32, count: u32, variant: u32) -> Vec<u8> {
    let mut state = seed;
    let mut packet = vec![0; REQUEST + RESPONSE];
    let root = next(&mut state) % count;
    let effects = next(&mut state) & 0xffff_ff00;
    let mut aggregate = 0.0_f32;
    for n in 0..count {
        let parent = if n == 0 {
            u32::MAX
        } else {
            next(&mut state) % n
        };
        let maximum = ((next(&mut state) % 16 + 1) * 2) as f32;
        let stage_count = [1, 2, 4][(next(&mut state) % 3) as usize];
        let mut amount = maximum;
        let mut ratio = ONE;
        let mut stage = 0;
        let mut flags = 2;
        if n == root {
            match variant {
                0 => {}
                1 => {
                    amount = 0.0;
                    ratio = 0;
                    flags = 0x12;
                }
                2 => {
                    amount = 0.0;
                    ratio = 0;
                    flags = 0xd2;
                }
                3 => {
                    amount = maximum * 0.5;
                    ratio = 0x3f00_0000;
                }
                4 => {
                    stage = stage_count;
                }
                _ => {
                    flags = 0x52;
                }
            }
        } else if variant == 0 && parent == root {
            flags |= 0x80;
        }
        aggregate += amount;
        let values = [
            parent,
            amount.to_bits(),
            maximum.to_bits(),
            amount.to_bits(),
            ratio,
            stage,
            stage_count,
            flags,
        ];
        for (i, value) in values.into_iter().enumerate() {
            write(&mut packet, 16 + 32 * n as usize + 4 * i, value);
        }
    }
    for (i, value) in [count, root, effects, aggregate.to_bits()]
        .into_iter()
        .enumerate()
    {
        write(&mut packet, 4 * i, value);
    }
    packet
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_NODE_CASCADE_ORACLE").expect("cascade oracle");
    let dll = std::env::var_os("FPARKAN_ANIMESH_DLL").expect("AniMesh.dll path");
    let mut command = std::process::Command::new(exe);
    command.arg(dll);
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn depleted_tree_matches_native_order() {
    let mut packet = vec![0; REQUEST + RESPONSE];
    write(&mut packet, 0, 5);
    write(&mut packet, 12, 37.0_f32.to_bits());
    for (n, (parent, maximum)) in [
        (u32::MAX, 10.0_f32),
        (0, 20.0),
        (0, 5.0),
        (1, 3.0),
        (1, 9.0),
    ]
    .into_iter()
    .enumerate()
    {
        let root = n == 0;
        let amount = if root { 0.0_f32 } else { maximum };
        let row = [
            parent,
            amount.to_bits(),
            maximum.to_bits(),
            amount.to_bits(),
            if root { 0 } else { ONE },
            0,
            1,
            if root { 0x12 } else { 2 },
        ];
        for (i, word) in row.into_iter().enumerate() {
            write(&mut packet, 16 + 32 * n + 4 * i, word);
        }
    }
    run_packet(&mut packet);
    let output = &packet[REQUEST..];
    assert_eq!(
        (read(output, 0), read(output, 4), read(output, 8)),
        (0, 1, 9)
    );
    let events: Vec<_> = (0..9)
        .map(|i| std::array::from_fn::<_, 3, _>(|j| read(output, (3 + 3 * i + j) * 4)))
        .collect();
    assert_eq!(
        events,
        [
            [2, 0, 0],
            [1, 1, 0],
            [2, 1, 0],
            [1, 3, 0],
            [2, 3, 0],
            [1, 4, 0],
            [2, 4, 0],
            [1, 2, 0],
            [2, 2, 0],
        ]
    );
    for n in 0..5 {
        let at = (51 + 7 * n) * 4;
        let values: [u32; 7] = std::array::from_fn(|i| read(output, at + 4 * i));
        assert_eq!(
            values,
            [0, 0, 0, 1, if n == 0 { 0x212 } else { 0x312 }, 0, 0]
        );
    }
}

#[test]
#[ignore = "requires the SHA-checked x86 Control/AniMesh cascade oracle"]
fn generated_matches_native() {
    use proptest::prelude::*;
    let strategy = (any::<u32>(), 1_u32..=8, 0_u32..=5);
    crate::property::compare(
        "Control.dll RVA 0x11130",
        crate::property::seed(0x11130),
        1024,
        strategy,
        |(seed, count, variant)| request(seed, count, variant),
        original,
        run_packet,
    );
}

#[derive(Clone, Copy)]
struct Row {
    parent: u32,
    stage: u32,
    flags: u32,
    amount: u32,
}

struct Reentrant {
    rows: Vec<Row>,
    calls: Vec<(u32, u32, u32)>,
    fail: bool,
}

impl StageCascadeContext for Reentrant {
    type Error = &'static str;
    fn count(&mut self) -> Result<u32, Self::Error> {
        Ok(self.rows.len() as u32)
    }
    fn stage(&mut self, n: u32) -> Result<u32, Self::Error> {
        Ok(self.rows[n as usize].stage)
    }
    fn flags(&mut self, n: u32) -> Result<u32, Self::Error> {
        let flags = self.rows[n as usize].flags;
        self.calls.push((4, n, flags));
        Ok(flags)
    }
    fn parent(&mut self, n: u32) -> Result<u32, Self::Error> {
        Ok(self.rows[n as usize].parent)
    }
    fn amount(&mut self, n: u32) -> Result<u32, Self::Error> {
        Ok(self.rows[n as usize].amount)
    }
    fn set_flags(&mut self, n: u32, flags: u32) -> Result<(), Self::Error> {
        self.calls.push((3, n, flags));
        self.rows[n as usize].flags = flags;
        Ok(())
    }
    fn update(&mut self, n: u32, effects: u32, _: &mut X87Stack) -> Result<(), Self::Error> {
        self.calls.push((2, n, effects));
        if n == 0 {
            self.rows[0].stage = 1;
        }
        if n == 1 {
            self.rows.push(Row {
                parent: 0,
                stage: 0,
                flags: 0,
                amount: 0x4000_0000,
            });
        }
        Ok(())
    }
    fn apply_delta(&mut self, n: u32, delta: u32, _: &mut X87Stack) -> Result<(), Self::Error> {
        self.calls.push((1, n, delta));
        if self.fail {
            Err("delta")
        } else {
            Ok(())
        }
    }
}

#[test]
fn rereads_flags_and_count_after_callbacks() {
    for fail in [false, true] {
        let mut ctx = Reentrant {
            rows: vec![
                Row {
                    parent: u32::MAX,
                    stage: 0,
                    flags: 0,
                    amount: 0,
                },
                Row {
                    parent: 0,
                    stage: 0,
                    flags: 0x80,
                    amount: ONE,
                },
            ],
            calls: Vec::new(),
            fail,
        };
        let mut stack = X87Stack::EMPTY;
        let result = propagate_node_stage_11130(&mut ctx, 0, 0xaabb_cc00, &mut stack);
        let mut expected = vec![
            (2, 0, 0xaabb_cc00),
            (4, 0, 0),
            (4, 1, 0x80),
            (3, 1, 0x180),
            (4, 1, 0x180),
            (3, 1, 0x100),
            (1, 1, 0xbf80_0000),
        ];
        if fail {
            assert_eq!(result, Err("delta"));
        } else {
            assert_eq!(result, Ok(()));
            expected.extend([
                (2, 1, 0xaabb_cc00),
                (4, 1, 0x100),
                (4, 2, 0),
                (3, 2, 0x100),
                (4, 2, 0x100),
                (3, 2, 0x100),
                (1, 2, 0xc000_0000),
                (2, 2, 0xaabb_cc00),
                (4, 2, 0x100),
            ]);
        }
        assert_eq!(ctx.calls, expected);
    }
}
