use super::*;

const OWNER: u32 = 0x1000_0000;
const TABLE: u32 = 0x2000_0000;

struct Host {
    devices: [[u32; 18]; 3],
    calls: Vec<(u32, u32)>,
    fail_at: Option<u32>,
}

impl ControlInitHost for Host {
    type Error = &'static str;

    fn query(
        &mut self,
        owner: &mut ControlInitImage,
        selector: u32,
        offset: u32,
        _: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        self.calls.push((selector, offset));
        if self.fail_at == Some(selector) {
            return Err("query");
        }
        owner[offset as usize / 4] = 0x3000_0000 + selector;
        if selector == 0x29 {
            owner[0x20 / 4] = 0x4000_0000;
        }
        Ok(())
    }
    fn get_queue(
        &mut self,
        _: &mut ControlInitImage,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        self.calls.push((0xffff_0001, 0));
        if self.fail_at == Some(0xffff_0001) {
            return Err("queue");
        }
        Ok(0x5000_0000)
    }
    fn get_world(
        &mut self,
        owner: &mut ControlInitImage,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        assert_eq!(owner[0x40 / 4], 0x5000_0000);
        self.calls.push((0xffff_0002, 0));
        if self.fail_at == Some(0xffff_0002) {
            return Err("world");
        }
        Ok(0x6000_0000)
    }
    fn device(&mut self, table: u32, index: u32) -> Result<&mut [u32; 18], Self::Error> {
        assert_eq!(table, TABLE);
        self.calls.push((0xffff_0003, index));
        if self.fail_at == Some(0xffff_1000 + index) {
            return Err("device");
        }
        self.devices.get_mut(index as usize).ok_or("missing device")
    }
}

#[test]
fn initialization_retains_world_and_binds_each_device_after_queries() {
    let mut owner = [0xa5a5_a5a5; 0x5c4 / 4];
    owner[0x5bc / 4] = TABLE;
    owner[0x5c0 / 4] = 2;
    let mut host = Host {
        devices: [[0xcccc_cccc; 18]; 3],
        calls: Vec::new(),
        fail_at: None,
    };
    let mut stack = X87Stack::EMPTY;
    initialize_interfaces_7830_4_0(
        &mut owner,
        NonZeroU32::new(OWNER).unwrap(),
        &mut host,
        &mut stack,
    )
    .unwrap();
    assert_eq!(
        host.calls,
        [
            (6, 0x1c),
            (0xb, 0x20),
            (0x18, 0x24),
            (0x20, 0x28),
            (0x201, 0x2c),
            (0x10, 0x30),
            (0x28, 0x34),
            (0x204, 0x38),
            (0x13, 0x3c),
            (0xffff_0001, 0),
            (0xffff_0002, 0),
            (0x29, 0x48),
            (0xffff_0003, 0),
            (0xffff_0003, 1),
        ]
    );
    assert_eq!(
        (owner[0x40 / 4], owner[0x44 / 4]),
        (0x5000_0000, 0x6000_0000)
    );
    assert_eq!((owner[0x1b8 / 4], owner[0x1b4 / 4]), (OWNER, 0x4000_0000));
    for device in &host.devices[..2] {
        assert_eq!(
            (device[15], device[16], device[17]),
            (OWNER, 0x4000_0000, OWNER + 4)
        );
        assert_eq!(device[14], 0xcccc_cccc);
    }
    assert_eq!(host.devices[2], [0xcccc_cccc; 18]);
}

#[test]
fn host_error_keeps_prior_stores_and_stops_the_prefix() {
    let mut owner = [0xa5a5_a5a5; 0x5c4 / 4];
    owner[0x5bc / 4] = TABLE;
    owner[0x5c0 / 4] = 3;
    let mut host = Host {
        devices: [[0xcccc_cccc; 18]; 3],
        calls: Vec::new(),
        fail_at: Some(0xffff_0002),
    };
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        initialize_interfaces_7830_4_0(
            &mut owner,
            NonZeroU32::new(OWNER).unwrap(),
            &mut host,
            &mut stack
        ),
        Err("world")
    );
    assert_eq!(owner[0x40 / 4], 0x5000_0000);
    assert_eq!(owner[0x44 / 4], 0xa5a5_a5a5);
    assert_eq!(owner[0x1b8 / 4], 0xa5a5_a5a5);
    assert_eq!(host.calls.last(), Some(&(0xffff_0002, 0)));
    assert_eq!(host.devices, [[0xcccc_cccc; 18]; 3]);

    let mut owner = [0xa5a5_a5a5; 0x5c4 / 4];
    owner[0x5bc / 4] = TABLE;
    owner[0x5c0 / 4] = 3;
    let mut host = Host {
        devices: [[0xcccc_cccc; 18]; 3],
        calls: Vec::new(),
        fail_at: Some(0xffff_1001),
    };
    assert_eq!(
        initialize_interfaces_7830_4_0(
            &mut owner,
            NonZeroU32::new(OWNER).unwrap(),
            &mut host,
            &mut stack
        ),
        Err("device")
    );
    assert_eq!(owner[0x1b8 / 4], OWNER);
    assert_eq!(host.devices[0][15], OWNER);
    assert_eq!(host.devices[1..], [[0xcccc_cccc; 18]; 2]);
    assert_eq!(host.calls.last(), Some(&(0xffff_0003, 1)));
}

// The fixture replaces only the two singleton getters and the three calls
// after the prefix. The owner, devices and call log are compared in full.
mod native {
    use super::*;
    use crate::{oracle, property};
    use proptest::prelude::*;
    use std::{path::PathBuf, process::Command};

    const OWNER_ID: u32 = 0x1000_0000;
    const TABLE_ID: u32 = 0x2000_0000;
    const SELECTORS: [u32; 10] = [6, 0xb, 0x18, 0x20, 0x201, 0x10, 0x28, 0x204, 0x13, 0x29];
    const OWNER_START: usize = 19;
    const DEVICES_START: usize = OWNER_START + 0x5c4 / 4;
    const COUNT: usize = DEVICES_START + 5 * 18;
    const EVENTS: usize = COUNT + 1;
    const WORDS: usize = EVENTS + 12 * 2;

    struct NativeHost {
        flags: u32,
        queue: u32,
        world: u32,
        secondary: u32,
        limit: u32,
        values: [u32; 10],
        indices: [u32; 4],
        devices: [[u32; 18]; 5],
        count: u32,
        events: [[u32; 2]; 12],
    }

    impl NativeHost {
        fn record(&mut self, selector: u32, value: u32) {
            self.events[self.count as usize] = [selector, value];
            self.count += 1;
        }
    }

    impl ControlInitHost for NativeHost {
        type Error = &'static str;

        fn query(
            &mut self,
            owner: &mut ControlInitImage,
            selector: u32,
            offset: u32,
            _: &mut X87Stack,
        ) -> Result<(), Self::Error> {
            self.record(selector, offset);
            let index = SELECTORS
                .iter()
                .position(|&value| value == selector)
                .ok_or("selector")?;
            owner[offset as usize / 4] = self.values[index];
            if selector == 0x29 {
                if self.flags & 1 != 0 {
                    owner[0x20 / 4] = self.secondary;
                }
                if self.flags & 2 != 0 {
                    owner[0x5c0 / 4] = self.limit;
                }
            }
            Ok(())
        }

        fn get_queue(
            &mut self,
            owner: &mut ControlInitImage,
            _: &mut X87Stack,
        ) -> Result<u32, Self::Error> {
            self.record(0xffff_0001, owner[0x3c / 4]);
            Ok(self.queue)
        }

        fn get_world(
            &mut self,
            owner: &mut ControlInitImage,
            _: &mut X87Stack,
        ) -> Result<u32, Self::Error> {
            self.record(0xffff_0002, owner[0x40 / 4]);
            Ok(self.world)
        }

        fn device(&mut self, table: u32, index: u32) -> Result<&mut [u32; 18], Self::Error> {
            if table != TABLE_ID {
                return Err("table");
            }
            let device = *self.indices.get(index as usize).ok_or("index")? as usize;
            self.devices.get_mut(device).ok_or("device")
        }
    }

    fn run(packet: &mut [u8]) -> u32 {
        let mut words: [u32; WORDS] = std::array::from_fn(|i| {
            u32::from_le_bytes(packet[4 * i..4 * i + 4].try_into().unwrap())
        });
        let mut owner = words[OWNER_START..DEVICES_START].try_into().unwrap();
        let mut host = NativeHost {
            flags: words[0],
            queue: words[1],
            world: words[2],
            secondary: words[3],
            limit: words[4],
            values: words[5..15].try_into().unwrap(),
            indices: words[15..19].try_into().unwrap(),
            devices: std::array::from_fn(|i| {
                words[DEVICES_START + i * 18..DEVICES_START + (i + 1) * 18]
                    .try_into()
                    .unwrap()
            }),
            count: 0,
            events: [[0; 2]; 12],
        };
        let mut stack = X87Stack::EMPTY;
        initialize_interfaces_7830_4_0(
            &mut owner,
            NonZeroU32::new(OWNER_ID).unwrap(),
            &mut host,
            &mut stack,
        )
        .unwrap();
        words[OWNER_START..DEVICES_START].copy_from_slice(&owner);
        for (i, device) in host.devices.iter().enumerate() {
            words[DEVICES_START + i * 18..DEVICES_START + (i + 1) * 18].copy_from_slice(device);
        }
        words[COUNT] = host.count;
        for (i, event) in host.events.iter().enumerate() {
            words[EVENTS + i * 2..EVENTS + (i + 1) * 2].copy_from_slice(event);
        }
        for (slot, value) in packet.chunks_exact_mut(4).zip(words) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
        0
    }

    fn encode(flags: u32, count: u32, limit: u32, indices: [u32; 4], seed: u32) -> Vec<u8> {
        let mut value = seed;
        let mut words: [u32; WORDS] = std::array::from_fn(|_| {
            value ^= value << 13;
            value ^= value >> 17;
            value ^= value << 5;
            value
        });
        words[0] = flags;
        words[4] = limit;
        if flags & 0x10 != 0 {
            words[1..=3].fill(0);
            words[5..15].fill(0);
        } else {
            if flags & 4 != 0 {
                for (index, value) in words[5..15].iter_mut().enumerate() {
                    if seed & (1 << index) != 0 {
                        *value = 0;
                    }
                }
            }
            if flags & 8 != 0 {
                if seed & 1 != 0 {
                    words[1] = 0;
                }
                if seed & 2 != 0 {
                    words[2] = 0;
                }
                if seed & 4 != 0 {
                    words[3] = 0;
                }
            }
        }
        words[15..19].copy_from_slice(&indices);
        words[OWNER_START + 0x5bc / 4] = TABLE_ID;
        words[OWNER_START + 0x5c0 / 4] = count;
        words.into_iter().flat_map(u32::to_le_bytes).collect()
    }

    fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
        let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/control-owner-init.exe");
        let root = std::env::var_os("FPARKAN_GOG_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
        let mut command = Command::new(exe);
        command.arg(root.join("Control.dll"));
        oracle::standalone_results(command, WORDS * 4, WORDS * 4, inputs)
    }

    #[test]
    #[ignore = "requires the SHA-checked GOG Control.dll and x86 control-owner-init.exe fixture"]
    fn fixed_prefix_cases_match_original() {
        fn store(packet: &mut [u8], index: usize, value: u32) {
            packet[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
        let mut absent = encode(0, 0, 0, [0, 1, 2, 3], 0x1234_5678);
        for word in [1, 2, 5 + 3] {
            store(&mut absent, word, 0);
        }
        let aliases = encode(0, 2, 2, [1, 1, 3, 0], 0xa5a5_5a5a);
        let cases = [absent, aliases, encode(0x13, 4, 0, [4, 3, 2, 1], 1)];
        for (input, (eax, expected)) in cases.iter().zip(original(&cases)) {
            let mut actual = input.clone();
            assert_eq!(run(&mut actual), eax);
            assert_eq!(actual, expected);
        }
    }

    #[test]
    #[ignore = "requires the SHA-checked GOG Control.dll and x86 control-owner-init.exe fixture"]
    fn prefix_matches_original() {
        for seed in [property::seed(0x7830), 1, u64::MAX] {
            property::compare(
                "Control.dll RVA 0x7830 message 4/0 prefix through 0x79f2",
                seed,
                1024,
                (
                    0u32..32,
                    0u32..=4,
                    0u32..=4,
                    proptest::array::uniform4(0u32..5),
                    any::<u32>(),
                ),
                |(flags, count, limit, indices, seed)| encode(flags, count, limit, indices, seed),
                original,
                run,
            );
        }
    }
}
