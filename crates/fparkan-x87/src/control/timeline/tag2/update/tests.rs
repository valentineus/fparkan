use super::*;
use crate::{
    control::{
        timeline::{
            tag2::Tag2FinishState,
            weapon_fire::{
                advance_weapon_2a190, ProjectileAsset, ProjectileCommand, WeaponFireArithmetic,
                WeaponFireHost, WeaponFireView,
            },
            TimelineBinding, TimelineClock, TimelineTrack, ONE,
        },
        weapon_target::{
            weapon_target_2a8c0, TargetPair, TargetTransform, WeaponTargetHost, WeaponTargetSource,
        },
    },
    property,
};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 53 * 4;
const RESPONSE: usize = 150 * 4;
const IDENTITY: [u32; 16] = [
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
];
const EMPTY_NAME: [u8; 32] = [0; 32];

struct Device {
    finish: Tag2FinishState,
    update: Tag2UpdateState,
    row_states: [u32; 3],
    row_bindings: [u32; 3],
    bindings: [Tag2Binding; 3],
    fire_bindings: [TimelineBinding; 3],
    tracks: [TimelineTrack; 3],
    clock: TimelineClock,
    flags: u32,
    kind: u32,
    hit: bool,
    values: [u32; 11],
    origin: [u32; 3],
    direction: [u32; 3],
    matrix: [u32; 16],
    source: WeaponTargetSource,
    events: Vec<(u32, u32)>,
}

impl Tag2FinishHost for Device {
    type Error = ();
    fn finish_state(&mut self) -> &mut Tag2FinishState {
        &mut self.finish
    }
    fn resource_value(&mut self, selector: u32, stack: &mut X87Stack) -> Result<(), ()> {
        self.events.push((2, selector));
        stack.fld_m32(self.values[selector as usize]);
        let _ = stack.fst_m32();
        Ok(())
    }
}

impl WeaponTargetHost for Device {
    type Scene = ();
    type Interface = ();
    fn lookup(&mut self, id: u32, _: &mut WeaponTargetSource, _: &mut X87Stack) -> Option<()> {
        self.events.push((3, id));
        self.hit.then_some(())
    }
    fn query(
        &mut self,
        _: (),
        selector: u32,
        _: &mut Option<()>,
        _: &mut WeaponTargetSource,
        _: &mut X87Stack,
    ) -> u32 {
        self.events.push((4, selector));
        0
    }
    fn interface_target(
        &mut self,
        _: (),
        _: TargetPair<'_>,
        _: u32,
        _: &mut [u32; 3],
        _: crate::control::weapon_target::TargetContext,
        _: &mut X87Stack,
    ) -> u32 {
        unreachable!()
    }
    fn scene_transform(
        &mut self,
        _: (),
        selector: u32,
        _: &mut WeaponTargetSource,
        _: &mut X87Stack,
    ) -> TargetTransform<'_> {
        self.events.push((5, selector));
        TargetTransform {
            status: 0,
            matrix: Some(&self.matrix),
        }
    }
}

impl Tag2UpdateHost for Device {
    fn update_state(&mut self) -> &mut Tag2UpdateState {
        &mut self.update
    }
    fn row_states(&self) -> &[u32] {
        &self.row_states
    }
    fn row_bindings(&self) -> &[u32] {
        &self.row_bindings
    }
    fn bindings(&self) -> &[Tag2Binding] {
        &self.bindings
    }
    fn device_kind_08(&mut self, _: &mut X87Stack) -> Result<u32, ()> {
        self.events.push((1, 0));
        Ok(self.kind)
    }
    fn authored_flags(&self) -> u32 {
        self.flags
    }
    fn advance_2a190(
        &mut self,
        row: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        normalize_cell: &mut u32,
    ) -> Result<WeaponFireEax, ()> {
        advance_weapon_2a190(
            self,
            (),
            row,
            &mut WeaponFireArithmetic {
                stack,
                mxcsr,
                normalize_cell,
            },
        )
        .map_err(|_| ())
    }
    fn target_2a8c0(&mut self, output: &mut [u32; 3], stack: &mut X87Stack) -> Result<bool, ()> {
        let mut source = self.source;
        let result = weapon_target_2a8c0(&mut source, output, self, stack).map_err(|_| ())?;
        self.source = source;
        Ok(result.is_some())
    }
    fn owner_identity_24(&mut self, _: &mut X87Stack) -> Result<u32, ()> {
        self.events.push((6, 0));
        Ok(0x55)
    }
    fn owner_position_0c(&mut self, identity: u32, _: &mut X87Stack) -> Result<[u32; 3], ()> {
        self.events.push((7, identity));
        Ok(self.origin)
    }
    fn point(&self, cpt: u32) -> Result<(CameraPoint, [u32; 3]), ()> {
        assert!(cpt < 3);
        Ok((
            CameraPoint {
                node: 0,
                position: [0; 3],
                direction: self.direction,
            },
            [ONE; 3],
        ))
    }
    fn point_matrix(
        &mut self,
        node: u32,
        mode: u32,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<Option<[u32; 16]>, ()> {
        assert_eq!(node, 0);
        self.events.push((8, mode));
        Ok(Some(IDENTITY))
    }
}

// The native fixture restricts 0x2a190 to its state-1 leaf. Its other
// providers are deliberately unreachable in these packets.
impl WeaponFireHost for Device {
    type Device = ();
    type Owner = ();
    type Queue = ();
    type Object = ();
    type Interface = ();
    type Error = ();
    fn weapon(&mut self, _: ()) -> Option<WeaponFireView<'_>> {
        Some(WeaponFireView {
            clock: &mut self.clock,
            tracks: &mut self.tracks,
            bindings: &self.fire_bindings,
            row_states: &mut self.row_states,
            rounds: &mut self.update.enabled,
            muzzle_speed: 0,
            convergence_gate: 0,
            sight_cpts: [0; 2],
            effect_group: -1,
            asset: ProjectileAsset {
                name: &EMPTY_NAME,
                archive: &EMPTY_NAME,
            },
        })
    }
    fn owner(&self, _: ()) -> Result<(), ()> {
        unreachable!()
    }
    fn effect_group_key(&self, _: ()) -> Result<u32, ()> {
        unreachable!()
    }
    fn effect_keys(&self, _: ()) -> Result<&[u32], ()> {
        unreachable!()
    }
    fn effect_2800(&mut self, _: (), _: u32, _: &mut WeaponFireArithmetic<'_>) -> Result<(), ()> {
        unreachable!()
    }
    fn muzzle_cpt(&self, _: (), _: u32) -> Result<u32, ()> {
        unreachable!()
    }
    fn point(&self, _: (), _: u32) -> Result<(CameraPoint, [u32; 3]), ()> {
        unreachable!()
    }
    fn point_matrix(
        &mut self,
        _: (),
        _: u32,
        _: u32,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<Option<[u32; 16]>, ()> {
        unreachable!()
    }
    fn sight_ray_filter(&self) -> Result<u32, ()> {
        unreachable!()
    }
    fn sight_minimum_range(&self) -> Result<u32, ()> {
        unreachable!()
    }
    fn sight_ray(
        &mut self,
        _: (),
        _: &[u32; 3],
        _: &[u32; 3],
        _: &[u32; 4],
        _: &mut [u32; 8],
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<i32, ()> {
        unreachable!()
    }
    fn get_queue(&mut self, _: &mut WeaponFireArithmetic<'_>) -> Result<(), ()> {
        unreachable!()
    }
    fn queue_30(
        &mut self,
        _: (),
        _: u32,
        _: &[u32; 16],
        _: u32,
        _: &mut WeaponFireArithmetic<'_>,
    ) -> Result<u32, ()> {
        unreachable!()
    }
    fn create_object(
        &mut self,
        _: u32,
        _: &[u8; 32],
        _: &[u8; 32],
        _: u32,
        _: &mut WeaponFireArithmetic<'_>,
    ) -> Result<Option<()>, ()> {
        unreachable!()
    }
    fn shooter_scene_24(&mut self, _: (), _: &mut WeaponFireArithmetic<'_>) -> Result<u32, ()> {
        unreachable!()
    }
    fn shooter_word_550(&self, _: ()) -> Result<u32, ()> {
        unreachable!()
    }
    fn shooter_velocity_200(&self, _: ()) -> Result<[u32; 3], ()> {
        unreachable!()
    }
    fn query_projectile(
        &mut self,
        _: (),
        _: u32,
        _: &mut WeaponFireArithmetic<'_>,
    ) -> Result<Option<()>, ()> {
        unreachable!()
    }
    fn projectile_command(
        &mut self,
        _: (),
        _: ProjectileCommand<'_, ()>,
        _: &mut WeaponFireArithmetic<'_>,
    ) -> Result<(), ()> {
        unreachable!()
    }
    fn projectile_vector_14(
        &mut self,
        _: (),
        _: u32,
        _: &mut WeaponFireArithmetic<'_>,
    ) -> Result<[u32; 3], ()> {
        unreachable!()
    }
    fn get_net_player_num(
        &mut self,
        _: &[u8; 32],
        _: &[u8; 32],
        _: [u32; 5],
        _: &mut WeaponFireArithmetic<'_>,
    ) -> Result<u32, ()> {
        unreachable!()
    }
    fn add_object_to_game(
        &mut self,
        _: (),
        _: u32,
        _: &mut WeaponFireArithmetic<'_>,
    ) -> Result<(), ()> {
        unreachable!()
    }
    fn resource_value(
        &mut self,
        _: (),
        selector: u32,
        arithmetic: &mut WeaponFireArithmetic<'_>,
    ) -> Result<(), ()> {
        Tag2FinishHost::resource_value(self, selector, arithmetic.stack)
    }
}

fn packet(input: [u32; 53]) -> Vec<u8> {
    let mut bytes: Vec<u8> = input.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let p: [u32; 53] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    let bindings = std::array::from_fn(|i| Tag2Binding {
        cpt: p[46 + i],
        flags: p[43 + i],
    });
    let mut matrix = IDENTITY;
    matrix[3] = p[17];
    matrix[7] = p[18];
    matrix[11] = p[19];
    let mut device = Device {
        finish: Tag2FinishState {
            mode: p[0],
            start_ms: p[1],
            inverse_ms: p[2],
            charge: p[3],
            indicator: p[4],
        },
        update: Tag2UpdateState {
            deadline_ms: p[5],
            duration_ms: p[6],
            mode_50: p[7],
            ready: p[8] as u8,
            threshold: p[9],
            enabled: p[10] as i32,
            row_count: p[11],
            row_cursor: p[12],
        },
        row_states: p[37..40].try_into().unwrap(),
        row_bindings: p[40..43].try_into().unwrap(),
        bindings,
        fire_bindings: std::array::from_fn(|i| TimelineBinding {
            node: i as u32,
            binding_flags: bindings[i].flags,
            authored_flags: 0,
            initial: 0,
            rate: 0,
        }),
        tracks: std::array::from_fn(|i| TimelineTrack {
            binding: p[40 + i],
            current: 0x3e80_0000,
            previous: 0x3f00_0000,
            target: 0x3f40_0000,
            wrap: 0,
        }),
        clock: TimelineClock {
            start_ms: p[1],
            end_ms: p[5],
            inverse_ms: p[2],
        },
        flags: p[13],
        kind: p[14],
        hit: p[16] != 0,
        values: p[26..37].try_into().unwrap(),
        origin: p[20..23].try_into().unwrap(),
        direction: p[23..26].try_into().unwrap(),
        matrix,
        source: WeaponTargetSource { pair: [0x1234, 0] },
        events: Vec::new(),
    };
    let mut stack = X87Stack::EMPTY;
    if p[50] != 0 {
        stack.fld_m32(p[51]);
    }
    let (mut mxcsr, mut cell) = (p[52], 0x1234_5678);
    update_29ca0(&mut device, p[15], &mut stack, &mut mxcsr, &mut cell).unwrap();
    assert_eq!(cell, 0x1234_5678);
    assert!(device.events.len() <= 32);
    let mut out = [0_u32; 150];
    out[..53].copy_from_slice(&p);
    out[0] = device.finish.mode;
    out[3] = device.finish.charge;
    out[4] = device.finish.indicator;
    out[5] = device.update.deadline_ms;
    out[6] = device.update.duration_ms;
    out[7] = device.update.mode_50;
    out[8] = u32::from(device.update.ready);
    out[9] = device.update.threshold;
    out[10] = device.update.enabled as u32;
    out[12] = device.update.row_cursor;
    out[37..40].copy_from_slice(&device.row_states);
    for (i, track) in device.tracks.iter().enumerate() {
        out[53 + 3 * i..56 + 3 * i].copy_from_slice(&[track.current, track.previous, track.target]);
    }
    out[62] = device.events.len() as u32;
    for (i, &(kind, value)) in device.events.iter().enumerate() {
        out[63 + 2 * i] = kind;
        out[64 + 2 * i] = value;
    }
    out[127] = u32::from(stack.status);
    out[128] = u32::from(stack.tags);
    let result = &mut bytes[REQUEST..];
    for (dst, value) in result.chunks_exact_mut(4).zip(out) {
        dst.copy_from_slice(&value.to_le_bytes());
    }
    for (dst, register) in result[129 * 4..149 * 4].chunks_exact_mut(10).zip(stack.st) {
        dst.copy_from_slice(&register);
    }
    result[149 * 4..150 * 4].copy_from_slice(&mxcsr.to_le_bytes());
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_TAG2_UPDATE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-tag2-step.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn baseline() -> [u32; 53] {
    let mut p = [0; 53];
    p[1] = 0x447a_0000;
    p[2] = ONE;
    p[3] = 0x4000_0000;
    p[4] = 0x3e80_0000;
    p[8] = 1;
    p[9] = ONE;
    p[10] = 10;
    p[11] = 3;
    p[15] = 0x447a_0000;
    p[17] = ONE;
    p[23] = ONE;
    p[26 + 3] = 0x4000_0000;
    p[26 + 8] = 0x4120_0000;
    p[26 + 9] = ONE;
    p[26 + 10] = 0x3f00_0000;
    p[40..43].copy_from_slice(&[0, 1, 2]);
    p[46..49].copy_from_slice(&[0, 1, 2]);
    p[52] = 0x1f80;
    p
}

#[test]
fn selector_above_threshold_keeps_duration() {
    let mut p = baseline();
    p[7] = 0x200;
    p[37..40].fill(1);
    p[26 + 1] = ONE;
    p[26 + 2] = 0x4000_0000;
    let mut bytes = packet(p);
    assert_eq!(run(&mut bytes), 0);
    let out: [u32; 150] = std::array::from_fn(|i| {
        u32::from_le_bytes(
            bytes[REQUEST + 4 * i..REQUEST + 4 * i + 4]
                .try_into()
                .unwrap(),
        )
    });
    // Native +0x29ca0, selector 2 = 2.0 and threshold = 1.0.
    assert_eq!(
        [out[0], out[3], out[4], out[5], out[6], out[7], out[9], out[10], out[12]],
        [4, 0x3f80_0000, 0x3e80_0000, 0x447a_8000, 0, 0, ONE, 9, 1]
    );
    assert_eq!(&out[62..71], &[4, 2, 9, 2, 1, 2, 2, 2, 3]);
    assert_eq!([out[127], out[128], out[149]], [0, 0xffff, 0x1f80]);
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 tag2 step oracle"]
fn fixed_update_matches_original() {
    let cases: &[&[(usize, u32)]] = &[
        &[],
        &[(14, 1)],
        &[(10, 0)],
        &[(26 + 1, ONE), (26 + 2, 0x4000_0000)],
        &[(8, 0)],
        &[(26 + 8, 0)],
        &[(16, 0)],
        &[(16, 1)],
        &[(16, 1), (17, 0x4180_0000)],
        &[(16, 1), (26 + 10, 0x3f80_0000)],
        &[(16, 1), (23, 0xbf80_0000)],
        &[(16, 1), (26 + 10, 0)],
        &[(16, 1), (26 + 9, 0)],
        &[(26 + 9, 0x7fc0_1234)],
        &[(16, 1), (17, 0x7fc0_1234)],
        &[(16, 1), (26 + 10, 0x7f80_1234)],
        &[(37, 1), (38, 1), (39, 1), (43, 0x40)],
        &[(37, 1), (38, 1), (39, 1), (13, 0x0200_0000), (44, 0x40)],
        &[
            (37, 1),
            (38, 1),
            (39, 1),
            (13, 0x0200_0000),
            (43, 0x40),
            (44, 0x40),
            (45, 0x40),
        ],
        &[
            (37, 1),
            (38, 1),
            (39, 1),
            (7, 0x200),
            (26 + 1, ONE),
            (26 + 2, 0x4000_0000),
        ],
        &[
            (37, 1),
            (38, 1),
            (39, 1),
            (50, 1),
            (51, 0x7f80_1234),
            (52, 0x9f80),
        ],
    ];
    let inputs: Vec<_> = cases
        .iter()
        .map(|changes| {
            let mut p = baseline();
            for &(i, value) in *changes {
                p[i] = value;
            }
            packet(p)
        })
        .collect();
    for (i, (input, (code, expected))) in inputs.iter().zip(native(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), code);
        for (j, (a, b)) in actual[REQUEST..]
            .chunks_exact(4)
            .zip(expected[REQUEST..].chunks_exact(4))
            .enumerate()
        {
            assert_eq!(a, b, "case {i}, word {j}");
        }
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 tag2 step oracle"]
fn generated_update_matches_original() {
    let scalar = prop_oneof![
        2 => any::<u32>(),
        4 => (-20.0_f32..20.0).prop_map(f32::to_bits),
        3 => proptest::sample::select(vec![0, 0x8000_0000, 1, ONE, 0xbf80_0000,
            0x7f80_0000, 0xff80_0000, 0x7fc0_1234, 0x7f80_5678, 0x7f7f_ffff]),
    ];
    let strategy =
        (any::<u32>(), proptest::collection::vec(scalar, 23)).prop_map(|(flags, values)| {
            let mut p = baseline();
            p[1..8].copy_from_slice(&values[0..7]);
            p[9] = values[7];
            p[15] = values[8];
            p[17..26].copy_from_slice(&values[9..18]);
            for (slot, value) in [1, 2, 3, 8, 9].into_iter().zip(&values[18..23]) {
                p[26 + slot] = *value;
            }
            p[0] = (flags >> 1) & 7;
            p[8] = (flags >> 4) & 1;
            p[10] = [0, 1, 10, u32::MAX][(flags as usize >> 5) & 3];
            p[11] = 1 + ((flags >> 7) % 3);
            p[12] = (flags >> 9) % 3;
            p[13] = if flags & 0x1000 != 0 { 0x0200_0000 } else { 0 };
            p[14] = (flags >> 13) & 1;
            p[16] = (flags >> 14) & 1;
            let active = (flags >> 15) & 1;
            p[37..40].fill(active);
            if active == 0 {
                p[7] = 0;
            }
            for i in 0..3 {
                p[43 + i] = ((flags >> (16 + i)) & 1) * 0x40;
            }
            p[43] = 0;
            p[50] = (flags >> 19) & 1;
            p[51] = values[0];
            p[52] = if flags & (1 << 20) != 0 {
                0x9f80
            } else {
                0x1f80
            };
            p
        });
    for seed in [property::seed(0x29ca0), 0, u64::MAX] {
        property::compare(
            "Control.dll RVA 0x29ca0",
            seed,
            1024,
            strategy.clone(),
            packet,
            native,
            run,
        );
    }
}
