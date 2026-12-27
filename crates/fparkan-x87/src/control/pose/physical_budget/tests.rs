use super::*;
use std::convert::Infallible;

const REQUEST: usize = 204;
const RESPONSE: usize = 1684;
const BASE: u32 = 0x1000_0000;
const TABLE: u32 = 0x2000_0000;
const DEVICES: u32 = 0x3000_0000;

struct Host {
    rates: [u32; 6],
    categories: [u32; 6],
    mutation: u32,
    mutation_index: u32,
    replacement: u32,
    reduced_count: u32,
    mutated: bool,
    outputs: [u32; 2],
    events: Vec<[u32; 4]>,
}

impl Host {
    fn index(device: u32) -> usize {
        let index = device.wrapping_sub(DEVICES) / 0x100;
        assert!(index < 6 && device == DEVICES + index * 0x100);
        index as usize
    }
}

impl PhysicalBudgetHost for Host {
    type Error = Infallible;

    fn read_word(&mut self, _: &ControlInitImage, address: u32) -> Result<u32, Infallible> {
        let offset = address.wrapping_sub(TABLE);
        assert!(offset % 4 == 0 && offset < 24);
        Ok(DEVICES + (offset / 4) * 0x100)
    }

    fn write_word(
        &mut self,
        _: &mut ControlInitImage,
        address: u32,
        value: u32,
    ) -> Result<(), Infallible> {
        let index = match address.wrapping_sub(BASE) {
            0x5dc => 0,
            0x5e0 => 1,
            _ => panic!("unexpected write {address:#x}"),
        };
        self.outputs[index] = value;
        Ok(())
    }

    fn rate(
        &mut self,
        _: &mut ControlInitImage,
        device: u32,
        seconds: u32,
        _: &mut [u32; 6],
        stack: &mut X87Stack,
    ) -> Result<(), Infallible> {
        let index = Self::index(device);
        self.events.push([1, index as u32, seconds, 0]);
        stack.fld_m32(self.rates[index]);
        Ok(())
    }

    fn category(
        &mut self,
        _: &mut ControlInitImage,
        ordinal: u32,
        _: &mut [u32; 6],
        _: &mut X87Stack,
    ) -> Result<u32, Infallible> {
        self.events.push([2, ordinal, 0, 0]);
        Ok(self.categories[ordinal as usize])
    }

    fn apply(
        &mut self,
        owner: &mut ControlInitImage,
        device: u32,
        seconds: u32,
        allocation: u32,
        scratch: &mut [u32; 6],
        _: &mut X87Stack,
    ) -> Result<(), Infallible> {
        self.events
            .push([3, Self::index(device) as u32, allocation, seconds]);
        if !self.mutated {
            self.mutated = true;
            if self.mutation & 1 != 0 {
                scratch[(self.mutation_index % 6) as usize] = self.replacement;
            }
            if self.mutation & 2 != 0 {
                owner[0x5c0 / 4] = self.reduced_count;
            }
        }
        Ok(())
    }
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_stack(bytes: &mut [u8], stack: &X87Stack) {
    put(bytes, 0, 0x007f);
    put(bytes, 4, u32::from(stack.status));
    put(bytes, 8, u32::from(stack.tags));
    bytes[28..108].copy_from_slice(stack.st.as_flattened());
}

fn packet(
    count: u32,
    seconds: u32,
    rates: [u32; 6],
    categories: [u32; 6],
    mutation: [u32; 4],
    scratch: [u32; 6],
) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    let fields = [count, seconds]
        .into_iter()
        .chain(rates)
        .chain(categories)
        .chain(mutation)
        .chain(scratch);
    for (index, value) in fields.enumerate() {
        put(&mut bytes, index * 4, value);
    }
    put_stack(&mut bytes[96..REQUEST], &X87Stack::EMPTY);
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    let mut owner = [0; std::mem::size_of::<ControlInitImage>() / 4];
    owner[0x5bc / 4] = TABLE;
    owner[0x5c0 / 4] = word(bytes, 0);
    let seconds = word(bytes, 4);
    let mut host = Host {
        rates: std::array::from_fn(|i| word(bytes, 8 + i * 4)),
        categories: std::array::from_fn(|i| word(bytes, 32 + i * 4)),
        mutation: word(bytes, 56),
        mutation_index: word(bytes, 60),
        replacement: word(bytes, 64),
        reduced_count: word(bytes, 68),
        mutated: false,
        outputs: [0; 2],
        events: Vec::new(),
    };
    let mut scratch = std::array::from_fn(|i| word(bytes, 72 + i * 4));
    let fp = &bytes[96..REQUEST];
    let mut stack = X87Stack {
        status: word(fp, 4) as u16,
        tags: word(fp, 8) as u16,
        st: std::array::from_fn(|i| fp[28 + i * 10..38 + i * 10].try_into().unwrap()),
    };
    update_physical_budget_2d340(
        &mut owner,
        NonZeroU32::new(BASE).unwrap(),
        seconds,
        &mut scratch,
        &mut stack,
        &mut host,
    )
    .unwrap();
    let output = &mut bytes[REQUEST..];
    for (i, value) in scratch
        .into_iter()
        .chain(host.outputs)
        .chain([host.events.len() as u32, owner[0x5c0 / 4]])
        .enumerate()
    {
        put(output, i * 4, value);
    }
    assert!(host.events.len() <= 96);
    for (i, event) in host.events.iter().enumerate() {
        for (j, value) in event.iter().enumerate() {
            put(output, 40 + i * 16 + j * 4, *value);
        }
    }
    put_stack(&mut output[1576..], &stack);
    0
}

fn oracle_command() -> std::process::Command {
    let exe =
        std::env::var_os("FPARKAN_CONTROL_PHYSICAL_BUDGET_ORACLE").expect("oracle executable");
    let dll = std::env::var_os("FPARKAN_CONTROL_DLL").expect("Control.dll path");
    let mut command = std::process::Command::new(exe);
    command.arg(dll);
    command
}

#[test]
fn empty_budget_clears_scratch_and_writes_negative_zero() {
    let mut bytes = packet(0, 0, [0; 6], [0; 6], [0; 4], [123; 6]);
    run_packet(&mut bytes);
    let output = &bytes[REQUEST..];
    assert!((0..6).all(|i| word(output, i * 4) == 0));
    assert_eq!([word(output, 24), word(output, 28)], [0x8000_0000; 2]);
    assert_eq!(word(output, 32), 0);
}

#[test]
#[ignore = "requires the SHA-checked x86 control_physical_budget oracle and GOG Control.dll"]
fn fixed_physical_budget_matches_native() {
    let rates = [
        0x3f80_0000,
        0xc000_0000,
        0x4000_0000,
        0xbf80_0000,
        0x4040_0000,
        0xc040_0000,
    ];
    let inputs = vec![
        packet(0, 0, rates, [0, 1, 2, 3, 4, 5], [0; 4], [1; 6]),
        packet(1, 0x3f80_0000, rates, [0; 6], [0; 4], [1; 6]),
        packet(6, 0x3f80_0000, rates, [0, 1, 2, 3, 4, 5], [0; 4], [1; 6]),
        packet(
            6,
            0x3e80_0000,
            rates,
            [5, 4, 3, 2, 1, 0],
            [3, 2, 0xbf80_0000, 2],
            [1; 6],
        ),
        packet(
            4,
            0x7f80_1234,
            [
                0x7fc0_4321,
                0x7f80_1234,
                0x7f80_0000,
                0xff80_0000,
                0,
                0x8000_0000,
            ],
            [0, 1, 2, 3, 4, 5],
            [0; 4],
            [1; 6],
        ),
    ];
    let results = crate::oracle::standalone_results(oracle_command(), REQUEST, RESPONSE, &inputs);
    for (case, (mut input, (_, expected))) in inputs.into_iter().zip(results).enumerate() {
        run_packet(&mut input);
        let differences: Vec<_> = input
            .chunks_exact(4)
            .zip(expected.chunks_exact(4))
            .enumerate()
            .filter_map(|(i, (actual, original))| {
                (actual != original).then(|| (i * 4, word(actual, 0), word(original, 0)))
            })
            .collect();
        assert!(differences.is_empty(), "case {case}: {differences:x?}");
    }
}

#[test]
#[ignore = "requires the SHA-checked x86 control_physical_budget oracle and GOG Control.dll"]
fn physical_budget_matches_native_properties() {
    use proptest::prelude::*;
    let float = prop_oneof![
        3 => prop::sample::select(vec![0, 0x8000_0000, 0x3f80_0000, 0xbf80_0000, 0x4000_0000, 0xc000_0000, 0x38d1_b717, 0x7f80_0000, 0xff80_0000, 0x7f80_1234, 0x7fc0_4321]).boxed(),
        1 => any::<u32>().boxed(),
    ];
    let cases = (
        0_u32..=6,
        float.clone(),
        proptest::array::uniform6(float),
        proptest::array::uniform6(0_u32..6),
        0_u32..4,
        0_u32..6,
        any::<u32>(),
        0_u32..=6,
    );
    crate::property::compare(
        "Control.dll RVA 0x2d340, 0x2dca0",
        crate::property::seed(0x2d340),
        1024,
        cases,
        |(count, seconds, rates, categories, mutation, index, replacement, reduced)| {
            packet(
                count,
                seconds,
                rates,
                categories,
                [mutation, index, replacement, reduced.min(count)],
                [0xdead_beef; 6],
            )
        },
        |inputs| crate::oracle::standalone_results(oracle_command(), REQUEST, RESPONSE, inputs),
        run_packet,
    );
}
