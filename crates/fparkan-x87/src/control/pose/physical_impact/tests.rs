use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const OWNER: u32 = 0x1000_0000;
const ROW_A: u32 = 0x2000_0000;
const ROW_B: u32 = 0x2100_0000;
const RECORD: u32 = 0x3000_0000;
const KIND: u32 = 0x4000_0000;
const COEFFICIENT: u32 = 0x5000_0000;
const SCENE: u32 = 0x6000_0000;
const QUERY: u32 = 0x6100_0000;
const OWNER_START: usize = 10;
const ROW_START: usize = OWNER_START + 0x5c4 / 4;
const RECORD_START: usize = ROW_START + 2 * 3 * 11;
const KIND_START: usize = RECORD_START + 18;
const COEFF_START: usize = KIND_START + 2;
const SPHERE_START: usize = COEFF_START + 6;
const STACK_START: usize = SPHERE_START + 4;
const EVENT_COUNT: usize = STACK_START + 22;
const EVENTS: usize = EVENT_COUNT + 1;
const WORDS: usize = EVENTS + 8 * 10;

struct Host<'a> {
    words: &'a mut [u32; WORDS],
    identities: usize,
}

impl Host<'_> {
    fn index(address: u32) -> Option<usize> {
        if address & 3 != 0 {
            return None;
        }
        for (base, start, length) in [
            (ROW_A, ROW_START, 3 * 11),
            (ROW_B, ROW_START + 3 * 11, 3 * 11),
            (RECORD, RECORD_START, 18),
            (KIND, KIND_START, 2),
            (COEFFICIENT, COEFF_START, 3),
            (COEFFICIENT + 0x100, COEFF_START + 3, 3),
        ] {
            let index = address.wrapping_sub(base) as usize / 4;
            if index < length {
                return Some(start + index);
            }
        }
        None
    }

    fn event(&mut self, value: [u32; 10]) -> Result<(), u32> {
        let count = self.words[EVENT_COUNT] as usize;
        if count >= 8 {
            return Err(count as u32);
        }
        self.words[EVENTS + count * 10..EVENTS + (count + 1) * 10].copy_from_slice(&value);
        self.words[EVENT_COUNT] += 1;
        Ok(())
    }

    fn touch_stack(stack: &mut X87Stack) {
        stack.fld_m32(ONE);
        stack.fstp_st0();
    }
}

impl PhysicalImpactHost for Host<'_> {
    type Error = u32;

    fn read_byte(&mut self, _: &ControlInitImage, address: u32) -> Result<u8, u32> {
        let index = Self::index(address & !3).ok_or(address)?;
        Ok((self.words[index] >> (8 * (address & 3))) as u8)
    }

    fn read_word(&mut self, _: &ControlInitImage, address: u32) -> Result<u32, u32> {
        Self::index(address)
            .map(|index| self.words[index])
            .ok_or(address)
    }

    fn identity(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        stack: &mut X87Stack,
        _: &mut u32,
    ) -> Result<u32, u32> {
        if receiver != SCENE || self.identities >= 2 {
            return Err(receiver);
        }
        let id = self.words[2 + self.identities];
        self.identities += 1;
        self.event([0x24, SCENE, id, self.identities as u32, 0, 0, 0, 0, 0, 0])?;
        if self.identities == 1 {
            if self.words[1] & 1 != 0 {
                owner[0x55c / 4] = ROW_B;
            }
            if self.words[1] & 2 != 0 {
                self.words[RECORD_START] = KIND + 4;
            }
        }
        if self.identities == 2 && self.words[1] & 4 != 0 {
            Self::touch_stack(stack);
        }
        Ok(id)
    }

    fn query_sphere(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        scene_id: u32,
        ordinal: u32,
        sphere: &mut [u32; 4],
        filter_rva: u32,
        stack: &mut X87Stack,
        _: &mut u32,
    ) -> Result<(), u32> {
        if receiver != QUERY || filter_rva != 0x436e0 {
            return Err(receiver);
        }
        self.event([
            0x0c, QUERY, scene_id, ordinal, 2, filter_rva, sphere[0], sphere[1], sphere[2],
            sphere[3],
        ])?;
        sphere.copy_from_slice(&self.words[SPHERE_START..SPHERE_START + 4]);
        if self.words[1] & 8 != 0 {
            self.words[RECORD_START] = KIND + 4;
        }
        if self.words[1] & 16 != 0 {
            self.words[RECORD_START + 13] = self.words[5];
            for i in 0..3 {
                self.words[RECORD_START + 7 + i] = self.words[6 + i];
            }
            self.words[RECORD_START + 14] = self.words[9];
        }
        if self.words[1] & 32 != 0 {
            owner[0x5b4 / 4] = COEFFICIENT + 0x100;
        }
        if self.words[1] & 64 != 0 {
            Self::touch_stack(stack);
        }
        Ok(())
    }

    fn apply_delta(
        &mut self,
        owner: &mut ControlInitImage,
        ordinal: u32,
        delta: u32,
        accumulate: u32,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<(), u32> {
        self.event([0x10f30, ordinal, delta, accumulate, 0, 0, 0, 0, 0, 0])?;
        if self.words[1] & 128 != 0 {
            owner[0x598 / 4] ^= 1;
        }
        Ok(())
    }
}

fn run(packet: &mut [u8]) -> u32 {
    let mut words: [u32; WORDS] =
        std::array::from_fn(|i| u32::from_le_bytes(packet[4 * i..4 * i + 4].try_into().unwrap()));
    let mut owner: ControlInitImage = words[OWNER_START..ROW_START].try_into().unwrap();
    let mut stack = X87Stack::EMPTY;
    stack.status = words[STACK_START] as u16;
    stack.tags = words[STACK_START + 1] as u16;
    for (i, value) in stack.st.iter_mut().flatten().enumerate() {
        *value = (words[STACK_START + 2 + i / 4] >> (8 * (i % 4))) as u8;
    }
    let mut errno = 0;
    let ordinal = words[0];
    words[EVENT_COUNT..].fill(0);
    apply_physical_impact_10030(
        &mut owner,
        NonZeroU32::new(OWNER).unwrap(),
        ordinal,
        RECORD,
        &mut Host {
            words: &mut words,
            identities: 0,
        },
        &mut stack,
        &mut errno,
    )
    .unwrap();
    words[OWNER_START..ROW_START].copy_from_slice(&owner);
    words[STACK_START] = u32::from(stack.status);
    words[STACK_START + 1] = u32::from(stack.tags);
    for (i, &value) in stack.st.iter().flatten().enumerate() {
        let shift = 8 * (i % 4);
        let word = &mut words[STACK_START + 2 + i / 4];
        *word = (*word & !(0xff << shift)) | (u32::from(value) << shift);
    }
    for (slot, word) in packet.chunks_exact_mut(4).zip(words) {
        slot.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/control-physical-impact.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, WORDS * 4, WORDS * 4, inputs)
}

#[test]
fn nonoverlapping_spheres_keep_the_native_zero() {
    // Control.dll +0x10030, CW 0x007f. The first input uses subnormal
    // radii and the second is the reduced seed 65584 counterexample.
    let cases = [
        (
            Case {
                position: [ONE, 0, 0],
                radius: 1,
                sphere: [0, 0, 0, 1],
                ..Case::default()
            },
            0x7826,
            0x3fff,
        ),
        (
            Case {
                seed: 0,
                ordinal: 0,
                kind: 3,
                post_kind: 0,
                behavior: 112,
                gates: 4,
                delta: 1,
                position: [0; 3],
                radius: 0,
                sphere: [242007518, 4286578688, 3212836864, 1118109696],
                coefficients: [3954457681, 3789200355],
                coefficient_mode: 1,
            },
            0x4026,
            0xffff,
        ),
    ];
    for (case, status, tags) in cases {
        let mut packet = encode(case);
        run(&mut packet);
        let word = |i: usize| u32::from_le_bytes(packet[4 * i..4 * i + 4].try_into().unwrap());
        assert_eq!(word(EVENT_COUNT), 3);
        assert_eq!(word(EVENTS + 20), 0x0c);
        assert_eq!(word(STACK_START), status);
        assert_eq!(word(STACK_START + 1), tags);
    }
}

#[derive(Clone, Copy, Debug)]
struct Case {
    seed: u32,
    ordinal: u32,
    kind: u32,
    post_kind: u32,
    behavior: u32,
    gates: u32,
    delta: u32,
    position: [u32; 3],
    radius: u32,
    sphere: [u32; 4],
    coefficients: [u32; 2],
    coefficient_mode: u32,
}

impl Default for Case {
    fn default() -> Self {
        Self {
            seed: 0x1234,
            ordinal: 1,
            kind: 3,
            post_kind: 4,
            behavior: 0,
            gates: 0,
            delta: 10.0_f32.to_bits(),
            position: [1.0_f32.to_bits(), 2.0_f32.to_bits(), 3.0_f32.to_bits()],
            radius: 5.0_f32.to_bits(),
            sphere: [0, 0, 0, 4.0_f32.to_bits()],
            coefficients: [0.5_f32.to_bits(), 0.01_f32.to_bits()],
            coefficient_mode: 0,
        }
    }
}

fn encode(case: Case) -> Vec<u8> {
    let mut random = case.seed | 1;
    let mut next = || {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        random
    };
    let mut words = [0_u32; WORDS];
    words[0] = case.ordinal;
    words[1] = case.behavior;
    words[2] = next();
    words[3] = next();
    words[4] = case.post_kind;
    words[5] = case.delta;
    words[6..9].copy_from_slice(&case.position);
    words[9] = case.radius;
    let owner = &mut words[OWNER_START..ROW_START];
    for word in owner.iter_mut() {
        *word = next();
    }
    owner[0x1c / 4] = SCENE;
    owner[0x28 / 4] = QUERY;
    owner[0x55c / 4] = if case.gates & 32 != 0 { ROW_B } else { ROW_A };
    owner[0x5b4 / 4] = match case.coefficient_mode {
        0 => 0,
        1 => COEFFICIENT,
        _ => COEFFICIENT + 0x100,
    };
    let parent = (case.ordinal + 1) % 3;
    for bank in 0..2 {
        for i in 0..3 {
            let row = ROW_START + (bank * 3 + i) * 11;
            for word in &mut words[row..row + 11] {
                *word = next();
            }
            words[row + 1] = u32::MAX;
            words[row + 10] &= !0x10;
            if i == case.ordinal as usize {
                words[row + 1] = match (case.gates & 16 != 0, bank) {
                    (true, _) => u32::MAX,
                    (false, 0) => parent,
                    (false, _) => (parent + 1) % 3,
                };
                if case.gates & 1 != 0 {
                    words[row + 10] |= 0x10;
                }
            }
            if i == parent as usize && case.gates & 2 != 0 {
                words[row + 10] |= 0x10;
            }
        }
    }
    let scene_id = words[2];
    let record = &mut words[RECORD_START..KIND_START];
    record[0] = KIND;
    record[1] = if case.gates & 4 != 0 {
        scene_id
    } else {
        scene_id ^ 1
    };
    record[2] = if case.gates & 8 != 0 {
        case.ordinal
    } else {
        case.ordinal + 1
    };
    record[7..10].copy_from_slice(&case.position);
    record[13] = case.delta;
    record[14] = case.radius;
    words[KIND_START] = case.kind;
    words[KIND_START + 1] = case.post_kind;
    words[COEFF_START + 1..COEFF_START + 3].copy_from_slice(&case.coefficients);
    words[COEFF_START + 4] = case.coefficients[1];
    words[COEFF_START + 5] = case.coefficients[0];
    words[SPHERE_START..STACK_START].copy_from_slice(&case.sphere);
    let mut stack = X87Stack::EMPTY;
    for _ in 0..next() % 3 {
        stack.fld_m32(next());
    }
    stack.status |= (next() & 0x473f) as u16;
    words[STACK_START] = u32::from(stack.status);
    words[STACK_START + 1] = u32::from(stack.tags);
    for (i, &value) in stack.st.iter().flatten().enumerate() {
        words[STACK_START + 2 + i / 4] |= u32::from(value) << (8 * (i % 4));
    }
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 physical impact fixture"]
fn boundaries_match_original() {
    let mut inputs = Vec::new();
    for delta in [0x436b_0000, 0x435a_aae4, 0x30d4] {
        inputs.push(encode(Case {
            kind: 2,
            delta,
            coefficients: [0x3eab_af10, 0x3966_afcd],
            coefficient_mode: 1,
            ..Case::default()
        }));
    }
    for kind in 0..=6 {
        for gates in [0, 1, 2, 4, 8, 12, 16, 32, 34, 48] {
            for mode in 0..3 {
                inputs.push(encode(Case {
                    kind,
                    gates,
                    coefficient_mode: mode,
                    ..Case::default()
                }));
            }
        }
    }
    for behavior in [0, 1, 2, 4, 8, 16, 32, 64, 128, 255] {
        for post_kind in [2, 3, 4, 5] {
            inputs.push(encode(Case {
                behavior,
                post_kind,
                coefficient_mode: 1,
                ..Case::default()
            }));
        }
    }
    for (sphere_radius, radius, distance) in [
        (8.0_f32, 2.0_f32, 1.0_f32),
        (2.0, 8.0, 1.0),
        (2.0, 8.0, 6.0),
        (2.0, 8.0, 8.0),
        (2.0, 8.0, 10.0),
        (2.0, 8.0, 11.0),
        (-2.0, 8.0, 1.0),
        (2.0, -8.0, 1.0),
    ] {
        for axis in 0..3 {
            let mut position = [0; 3];
            position[axis] = distance.to_bits();
            inputs.push(encode(Case {
                position,
                radius: radius.to_bits(),
                sphere: [0, 0, 0, sphere_radius.to_bits()],
                ..Case::default()
            }));
        }
    }
    for radius in [
        0,
        0x8000_0000,
        1,
        1.0_f32.to_bits(),
        8.0_f32.to_bits(),
        0x7f80_0000,
        0x7fc1_2345,
        0x7f80_0111,
    ] {
        for distance in [
            0,
            1.0_f32.to_bits(),
            4.0_f32.to_bits(),
            9.0_f32.to_bits(),
            20.0_f32.to_bits(),
            0x7fc1_2345,
        ] {
            inputs.push(encode(Case {
                position: [distance, 0, 0],
                radius,
                sphere: [0, 0, 0, radius],
                ..Case::default()
            }));
        }
    }
    for value in [
        0,
        0x8000_0000,
        1,
        0x3f80_0000,
        0xbf80_0000,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0x7f80_0111,
    ] {
        for mode in 0..3 {
            inputs.push(encode(Case {
                kind: 2,
                delta: value,
                coefficient_mode: mode,
                coefficients: [value, value],
                ..Case::default()
            }));
        }
    }
    for (index, (input, (_, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        let mut actual = input.clone();
        run(&mut actual);
        if let Some(i) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "fixed case {index}, byte {i:#x}: original {:#04x}, Rust {:#04x}",
                expected[i], actual[i]
            );
        }
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 physical impact fixture"]
fn properties_match_original() {
    let floats = prop_oneof![
        any::<u32>(),
        (-2000_i32..=2000).prop_map(|x| (x as f32 * 0.125).to_bits()),
        prop::sample::select(vec![
            0,
            0x8000_0000,
            1,
            0x007f_ffff,
            0x0080_0000,
            0x3f80_0000,
            0xbf80_0000,
            0x7f80_0000,
            0xff80_0000,
            0x7fc1_2345,
            0x7f80_0111,
        ]),
    ];
    property::compare(
        "Control.dll RVA 0x10030",
        property::seed(0x10030),
        1024,
        (
            any::<u32>(),
            0_u32..3,
            0_u32..7,
            0_u32..7,
            any::<u8>(),
            any::<u8>(),
            floats.clone(),
            prop::array::uniform3(floats.clone()),
            floats.clone(),
            prop::array::uniform4(floats.clone()),
            prop::array::uniform2(floats),
            0_u32..3,
        ),
        |(
            seed,
            ordinal,
            kind,
            post_kind,
            behavior,
            gates,
            delta,
            position,
            radius,
            sphere,
            coefficients,
            coefficient_mode,
        )| {
            encode(Case {
                seed,
                ordinal,
                kind,
                post_kind,
                behavior: u32::from(behavior),
                gates: u32::from(gates),
                delta,
                position,
                radius,
                sphere,
                coefficients,
                coefficient_mode,
            })
        },
        original,
        run,
    );
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 physical impact fixture"]
fn sphere_intersections_match_original() {
    property::compare(
        "Control.dll RVA 0x10030 sphere intersections",
        property::seed(0x10030_0001),
        1024,
        (
            any::<u32>(),
            1_i32..=512,
            1_i32..=512,
            0_u32..5,
            0_usize..3,
            prop::array::uniform3(-512_i32..=512),
            any::<bool>(),
            -800_i32..=800,
            prop::array::uniform2(-32_i32..=32),
            0_u32..3,
        ),
        |(seed, outer, inner, branch, axis, center, negative, delta, coefficients, mode)| {
            let outer = outer as f32 * 0.125;
            let inner = inner as f32 * 0.125;
            let sum = outer + inner;
            let difference = (outer - inner).abs();
            let distance = match branch {
                0 => sum + 0.125,
                1 => difference * 0.5,
                2 => (sum + difference) * 0.5,
                3 => sum,
                _ => difference,
            };
            let center = center.map(|x| x as f32 * 0.125);
            let mut position = center;
            position[axis] += if negative { -distance } else { distance };
            encode(Case {
                seed,
                ordinal: seed % 3,
                kind: 3,
                delta: (delta as f32 * 0.125).to_bits(),
                position: position.map(f32::to_bits),
                radius: inner.to_bits(),
                sphere: [
                    center[0].to_bits(),
                    center[1].to_bits(),
                    center[2].to_bits(),
                    outer.to_bits(),
                ],
                coefficients: coefficients.map(|x| (x as f32 * 0.0625).to_bits()),
                coefficient_mode: mode,
                ..Case::default()
            })
        },
        original,
        run,
    );
}
