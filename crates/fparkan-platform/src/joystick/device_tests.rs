use super::{
    device::{create_joy, release_joy, DeviceApi, DeviceState},
    query::{query_joy, QueryApi, QueryState},
};

const GUARD: u32 = 0xa5a5a5a5;
const E_FAIL: u32 = 0x80004005;
const S_FALSE: u32 = 1;
const WINDOW: u32 = 0x00120034;
const STEPS: usize = 8;
const EVENTS: usize = 256;
const TABLE_BYTES: usize = 956;
const BYTES: usize = 13384;
/// Global memory handles are this plus the block id.
const HANDLE: u32 = 0x100;

const QUERY: u32 = 0;
const CREATE: u32 = 1;
const RELEASE: u32 = 2;

/// Mirrors `joyDevice::Tables` in tools/oracle/joy_device.inl.
#[derive(Clone)]
struct Tables {
    query_caps: [u32; 11],
    guids: [[u32; 4]; 4],
    caps: [[u32; 11]; 4],
    current: [u8; 320],
    previous: [u8; 320],
    devices: [u32; 4],
    extended: [u32; 4],
}

impl Tables {
    fn guard() -> Self {
        Self {
            query_caps: [GUARD; 11],
            guids: [[GUARD; 4]; 4],
            caps: [[GUARD; 11]; 4],
            current: [0xa5; 320],
            previous: [0xa5; 320],
            devices: [GUARD; 4],
            extended: [GUARD; 4],
        }
    }

    fn write(&self, bytes: &mut Vec<u8>) {
        let start = bytes.len();
        let words = self
            .query_caps
            .iter()
            .chain(self.guids.as_flattened())
            .chain(self.caps.as_flattened());
        bytes.extend(words.flat_map(|word| word.to_le_bytes()));
        bytes.extend(self.current);
        bytes.extend(self.previous);
        let words = self.devices.iter().chain(&self.extended);
        bytes.extend(words.flat_map(|word| word.to_le_bytes()));
        assert_eq!(bytes.len() - start, TABLE_BYTES);
    }

    fn read(reader: &mut Reader<'_>) -> Self {
        Self {
            query_caps: reader.words(),
            guids: std::array::from_fn(|_| reader.words()),
            caps: std::array::from_fn(|_| reader.words()),
            current: reader.bytes(),
            previous: reader.bytes(),
            devices: reader.words(),
            extended: reader.words(),
        }
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn bytes<const N: usize>(&mut self) -> [u8; N] {
        let (head, tail) = self.0.split_at(N);
        self.0 = tail;
        head.try_into().unwrap()
    }

    fn words<const N: usize>(&mut self) -> [u32; N] {
        std::array::from_fn(|_| u32::from_le_bytes(self.bytes()))
    }
}

/// Mirrors `joyDevice::Packet` in tools/oracle/joy_device.inl. Pointers are
/// stable ids: 1 GUIDs, 2 devices, 3 interfaces, 4 capabilities, 5 current
/// state, 6 previous state, 10 DirectInput, 20+i device, 30+i interface.
#[derive(Clone)]
struct Packet {
    steps: u32,
    globals: [u32; 10],
    /// kind, a, b, enumerated, fail op, fail index, code, EAX, fault, calls,
    /// then the ten globals after the step.
    step: [[u32; 20]; STEPS],
    /// The initial and the final tables.
    tables: Tables,
    /// The tables after each step that ran.
    after: [Tables; STEPS],
    events: [[u32; 4]; EVENTS],
}

impl Packet {
    fn new(count: u32, open: u32, steps: &[[u32; 20]]) -> Self {
        assert!(!steps.is_empty() && steps.len() <= STEPS);
        let mut step = [[GUARD; 20]; STEPS];
        step[..steps.len()].copy_from_slice(steps);
        Self {
            steps: steps.len() as u32,
            globals: [
                0,
                0x400000,
                0xbbaa0000 | (count << 8) | open,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            step,
            tables: Tables::guard(),
            after: std::array::from_fn(|_| Tables::guard()),
            events: [[GUARD; 4]; EVENTS],
        }
    }

    /// DirectInput and all six tables exist, allocated for `count` devices;
    /// the first `count` slots hold open interfaces. With `open` at zero this
    /// is the state after the open counter wrapped from 255.
    fn live(count: u32, open: u32, steps: &[[u32; 20]]) -> Self {
        let mut packet = Self::new(count, open, steps);
        packet.globals[3..].copy_from_slice(&[10, 2, 3, 1, 5, 6, 4]);
        for i in 0..count as usize {
            packet.tables.devices[i] = 20 + i as u32;
            packet.tables.extended[i] = 30 + i as u32;
        }
        packet
    }

    fn bytes(&self) -> Vec<u8> {
        let words = std::iter::once(&self.steps)
            .chain(&self.globals)
            .chain(self.step.as_flattened());
        let mut bytes: Vec<u8> = words.flat_map(|word| word.to_le_bytes()).collect();
        self.tables.write(&mut bytes);
        for tables in &self.after {
            tables.write(&mut bytes);
        }
        bytes.extend(
            self.events
                .as_flattened()
                .iter()
                .flat_map(|word| word.to_le_bytes()),
        );
        assert_eq!(bytes.len(), BYTES);
        bytes
    }

    fn read(bytes: &[u8]) -> Self {
        assert_eq!(bytes.len(), BYTES, "malformed Joystick.dll device packet");
        let mut reader = Reader(bytes);
        let [steps] = reader.words();
        let globals = reader.words();
        let step = std::array::from_fn(|_| reader.words());
        let tables = Tables::read(&mut reader);
        let after = std::array::from_fn(|_| Tables::read(&mut reader));
        let events = std::array::from_fn(|_| reader.words());
        assert!(reader.0.is_empty());
        Self {
            steps,
            globals,
            step,
            tables,
            after,
            events,
        }
    }
}

fn step(kind: u32, a: u32, b: u32, enumerated: u32) -> [u32; 20] {
    let mut step = [GUARD; 20];
    step[..10].copy_from_slice(&[kind, a, b, enumerated, 0, 0, 0, GUARD, 0, GUARD]);
    step
}

fn count_query(enumerated: u32) -> [u32; 20] {
    step(QUERY, 0xaabbccdd, 0, enumerated)
}

fn caps_query(index: u32, enumerated: u32) -> [u32; 20] {
    step(QUERY, index, 1, enumerated)
}

fn create(index: u32, enumerated: u32) -> [u32; 20] {
    step(CREATE, WINDOW, index, enumerated)
}

fn release(index: u32) -> [u32; 20] {
    step(RELEASE, index, 0, 0)
}

fn fail(step: [u32; 20], op: u32, index: u32) -> [u32; 20] {
    fail_with(step, op, index, E_FAIL)
}

/// The DLL tests every HRESULT against zero, so a success code such as
/// S_FALSE takes the failure branch as well.
fn fail_with(mut step: [u32; 20], op: u32, index: u32, code: u32) -> [u32; 20] {
    step[4..7].copy_from_slice(&[op, index, code]);
    step
}

/// Entry sizes of the blocks with ids 1..=6.
const STRIDES: [u32; 6] = [16, 4, 4, 44, 80, 80];

/// The Rust counterpart of the fake DirectInput and global memory in
/// joy_device.inl. Table storage is recognised by address.
struct Api<'a> {
    step: u32,
    enumerated: u32,
    failure: [u32; 3],
    events: &'a mut [[u32; 4]; EVENTS],
    calls: usize,
    /// Addresses of the blocks with ids 1..=6.
    blocks: [usize; 6],
    /// Bytes requested for the blocks with ids 1..=6; zero once freed.
    sizes: [u32; 6],
    query_caps: usize,
}

impl Api<'_> {
    fn log(&mut self, op: u32, a: u32, b: u32, c: u32) {
        self.events[self.calls] = [op, a, b, c];
        self.calls += 1;
    }

    fn reply(&self, op: u32, index: u32) -> u32 {
        if self.failure[..2] == [op, index] {
            self.failure[2]
        } else {
            0
        }
    }
}

impl QueryApi for Api<'_> {
    fn create(&mut self, instance: u32, version: u32, out: &mut u32, outer: u32) -> u32 {
        self.log(1, instance, version, outer);
        let result = self.reply(1, 0);
        if result == 0 {
            *out = 10;
        }
        result
    }

    fn enumerate(
        &mut self,
        input: u32,
        kind: u32,
        context: u32,
        flags: u32,
        callback: &mut dyn FnMut(&[u32; 5]) -> u32,
    ) -> u32 {
        assert_eq!(input, 10);
        assert!(context == 0 || context == 1);
        self.log(2, kind, context, flags);
        for i in 0..self.enumerated {
            let tag = (self.step << 8) + i;
            let instance = [
                0x244,
                0x11110000 + tag,
                0x22220000 + tag,
                0x33330000 + tag,
                0x44440000 + tag,
            ];
            assert_eq!(callback(&instance), 1);
        }
        self.reply(2, 0)
    }

    fn allocate<T: Copy + Default>(&mut self, flags: u32, size: u32, memory: &mut [T]) -> u32 {
        self.log(3, flags, size, 0);
        assert_eq!(std::mem::size_of_val(memory), size as usize);
        let address = memory.as_ptr() as usize;
        let id = self
            .blocks
            .iter()
            .position(|&block| block == address)
            .expect("allocation outside the table storage") as u32
            + 1;
        if self.reply(3, id) != 0 {
            return 0;
        }
        if flags & 0x40 != 0 {
            memory.fill(T::default());
        }
        self.sizes[id as usize - 1] = size;
        HANDLE + id
    }

    fn lock(&mut self, handle: u32) -> u32 {
        self.log(4, handle, 0, 0);
        if handle == 0 {
            return 0;
        }
        let id = handle - HANDLE;
        assert!((1..=6).contains(&id));
        if self.reply(4, id) != 0 {
            0
        } else {
            id
        }
    }

    fn handle(&mut self, ptr: u32) -> u32 {
        assert!((1..=6).contains(&ptr));
        self.log(10, ptr, 0, 0);
        HANDLE + ptr
    }

    fn unlock(&mut self, handle: u32) -> u32 {
        assert!((HANDLE + 1..=HANDLE + 6).contains(&handle));
        self.log(11, handle, 0, 0);
        0
    }

    /// Returns the handle, as GlobalFree does on failure.
    fn free(&mut self, handle: u32) -> u32 {
        assert!((HANDLE + 1..=HANDLE + 6).contains(&handle));
        self.log(12, handle, 0, 0);
        self.sizes[(handle - HANDLE) as usize - 1] = 0;
        handle
    }

    fn device(&mut self, input: u32, guid: &[u32; 4], out: &mut u32, outer: u32) -> u32 {
        assert_eq!(input, 10);
        let offset = (guid.as_ptr() as usize).wrapping_sub(self.blocks[0]);
        assert!(
            offset.is_multiple_of(16) && offset < 64,
            "GUID outside the table"
        );
        let index = offset / 16;
        assert_eq!(out as *mut u32 as usize, self.blocks[1] + 4 * index);
        let index = index as u32;
        self.log(5, index, guid[0], outer);
        let result = self.reply(5, index);
        if result == 0 {
            *out = 20 + index;
        }
        result
    }

    fn query(&mut self, device: u32, iid_rva: u32, out: &mut u32) -> u32 {
        let index = device - 20;
        self.log(6, index, iid_rva, 0);
        assert_eq!(
            out as *mut u32 as usize,
            self.blocks[2] + 4 * index as usize
        );
        let result = self.reply(6, index);
        if result == 0 {
            *out = 30 + index;
        }
        result
    }

    fn format(&mut self, device: u32, data_rva: u32) -> u32 {
        let index = device - 30;
        self.log(7, index, data_rva, 0);
        self.reply(7, index)
    }

    fn caps(&mut self, device: u32, out: &mut [u32; 11]) -> u32 {
        let index = device - 30;
        let address = out.as_ptr() as usize;
        let slot = if address == self.query_caps {
            u32::MAX
        } else {
            let offset = address.wrapping_sub(self.blocks[3]);
            assert!(
                offset.is_multiple_of(44) && offset < 176,
                "capabilities outside the table"
            );
            (offset / 44) as u32
        };
        self.log(8, index, out[0], slot);
        assert_eq!(out[1..], [0; 10]);
        let result = self.reply(8, index);
        if result == 0 {
            for (j, word) in out.iter_mut().enumerate().skip(1) {
                *word = 0xc0000000 + index * 256 + j as u32;
            }
        }
        result
    }

    fn block_size(&self, ptr: u32) -> u32 {
        match ptr {
            1..=6 => self.sizes[ptr as usize - 1],
            _ => 0,
        }
    }

    fn release(&mut self, object: u32) -> u32 {
        self.log(9, object, 0, 0);
        0x5e1e0000 | object << 8
    }
}

impl DeviceApi for Api<'_> {
    fn cooperate(&mut self, device: u32, window: u32, flags: u32) -> u32 {
        let index = device - 30;
        self.log(13, index, window, flags);
        self.reply(13, index)
    }
}

/// Runs the steps until the first fault and returns how many ran.
fn run(packet: &mut Packet) -> u32 {
    let Packet {
        steps,
        globals,
        step,
        tables,
        after,
        events,
    } = packet;
    // A table present in the initial state holds the initial count of entries.
    let count = (globals[2] >> 8) & 0xff;
    let mut sizes = [0; 6];
    for &table in &globals[4..] {
        if table != 0 {
            sizes[table as usize - 1] = count * STRIDES[table as usize - 1];
        }
    }
    let Tables {
        query_caps,
        guids,
        caps,
        current,
        previous,
        devices,
        extended,
    } = tables;
    let mut api = Api {
        step: 0,
        enumerated: 0,
        failure: [0; 3],
        events,
        calls: 0,
        blocks: [
            guids.as_ptr() as usize,
            devices.as_ptr() as usize,
            extended.as_ptr() as usize,
            caps.as_ptr() as usize,
            current.as_ptr() as usize,
            previous.as_ptr() as usize,
        ],
        sizes,
        query_caps: query_caps.as_ptr() as usize,
    };
    let mut executed = 0;
    for (n, s) in step.iter_mut().enumerate().take(*steps as usize) {
        api.step = n as u32;
        api.enumerated = s[3];
        api.failure = [s[4], s[5], s[6]];
        let result = match s[0] {
            QUERY => {
                let mut state = QueryState {
                    globals: &mut *globals,
                    guids: &mut guids[..],
                    devices: &mut devices[..],
                    extended: &mut extended[..],
                };
                let buffer = (s[2] != 0).then_some(&mut *query_caps);
                query_joy(&mut state, &mut s[1], buffer, &mut api)
            }
            kind => {
                let mut state = DeviceState {
                    globals: &mut *globals,
                    guids: &mut guids[..],
                    devices: &mut devices[..],
                    extended: &mut extended[..],
                    caps: &mut caps[..],
                    current: &mut current[..],
                    previous: &mut previous[..],
                };
                if kind == CREATE {
                    create_joy(&mut state, s[1], s[2], &mut api)
                } else {
                    release_joy(&mut state, s[1], &mut api)
                }
            }
        };
        match result {
            Ok(eax) => s[7] = eax,
            Err(rva) => {
                s[7] = 0;
                s[8] = rva;
            }
        }
        s[9] = api.calls as u32;
        s[10..].copy_from_slice(&globals[..]);
        after[n] = Tables {
            query_caps: *query_caps,
            guids: *guids,
            caps: *caps,
            current: *current,
            previous: *previous,
            devices: *devices,
            extended: *extended,
        };
        executed += 1;
        if s[8] != 0 {
            break;
        }
    }
    executed
}

fn compare(inputs: Vec<Packet>) {
    let inputs: Vec<Vec<u8>> = inputs.iter().map(Packet::bytes).collect();
    crate::oracle::compare_abi(
        "Joystick.dll",
        0x14a0,
        0x6360,
        "joydevice",
        &inputs,
        |bytes| {
            let mut packet = Packet::read(bytes);
            let executed = run(&mut packet);
            bytes.copy_from_slice(&packet.bytes());
            executed
        },
    );
}

fn vectors() -> Vec<Packet> {
    let mut inputs = Vec::new();

    // World3D order: count, open the first device, release it. Then a
    // reopen of the last index, double release and a release after cleanup.
    for n in 0..=4u32 {
        let last = n.saturating_sub(1);
        inputs.push(Packet::new(
            0,
            0,
            &[
                count_query(n),
                create(0, n),
                create(last, 0),
                release(last),
                release(0),
                release(0),
            ],
        ));
    }
    inputs.push(Packet::new(
        4,
        0,
        &[
            create(3, 4),
            create(0, 0),
            create(1, 0),
            create(2, 0),
            release(0),
            release(1),
            release(2),
            release(3),
        ],
    ));
    inputs.push(Packet::new(3, 0, &[create(2, 2), release(2)]));

    // The signed index check. A negative index passes it.
    inputs.push(Packet::new(
        2,
        0,
        &[
            create(2, 2),
            create(0x7fffffff, 2),
            release(2),
            release(0x7fffffff),
            release(u32::MAX),
        ],
    ));
    inputs.push(Packet::new(1, 0, &[release(0)]));

    // Table offsets wrap modulo 2^32: 0x80000000 + k and 0xc0000000 + k
    // address slot k on both paths.
    inputs.push(Packet::new(
        3,
        0,
        &[
            create(0x80000001, 3),
            create(0xc0000002, 0),
            create(0x80000000, 0),
            release(0xc0000001),
            release(0x80000002),
            release(0xc0000000),
        ],
    ));
    for (op, index) in [(5, 1), (6, 1), (7, 1), (8, 1)] {
        inputs.push(Packet::new(
            3,
            0,
            &[fail(create(0xc0000001, 3), op, index), release(0x80000001)],
        ));
    }
    for (op, index) in [(5, 1), (6, 1), (13, 1), (7, 1), (8, 1)] {
        inputs.push(Packet::new(
            2,
            0,
            &[
                create(0, 2),
                fail(create(0x80000001, 0), op, index),
                release(0xc0000001),
                release(0),
            ],
        ));
    }
    let mut no_interfaces = Packet::live(2, 1, &[release(0x80000001)]);
    no_interfaces.globals[5] = 0;
    inputs.push(no_interfaces);
    let mut no_devices = Packet::live(2, 1, &[release(0xc0000001)]);
    no_devices.globals[4] = 0;
    inputs.push(no_devices);

    // S_FALSE fails every checked call as well.
    for (op, index) in [(1, 0), (2, 0), (5, 1), (6, 1), (7, 1), (8, 1)] {
        inputs.push(Packet::new(
            3,
            0,
            &[fail_with(create(1, 3), op, index, S_FALSE), release(1)],
        ));
    }
    for op in [1, 2] {
        inputs.push(Packet::new(
            0,
            0,
            &[fail_with(create(0x80000000, 0), op, 0, S_FALSE)],
        ));
    }
    for (op, index) in [(5, 1), (6, 1), (13, 1), (7, 1), (8, 1)] {
        inputs.push(Packet::new(
            2,
            0,
            &[
                create(0, 2),
                fail_with(create(1, 0), op, index, S_FALSE),
                release(1),
                release(0),
            ],
        ));
    }

    // First open, every injected failure. A table missing from the
    // failure tail is read through a null pointer when the count is positive.
    let first = [
        (1, 0),
        (3, 1),
        (3, 4),
        (3, 5),
        (3, 6),
        (2, 0),
        (3, 2),
        (3, 3),
        (4, 1),
        (4, 4),
        (4, 5),
        (4, 6),
        (4, 2),
        (4, 3),
    ];
    for (op, index) in first {
        inputs.push(Packet::new(
            3,
            0,
            &[fail(create(1, 3), op, index), release(1)],
        ));
        for negative in [u32::MAX, 0x80000000] {
            inputs.push(Packet::new(
                0,
                0,
                &[fail(create(negative, 0), op, index), release(0)],
            ));
        }
    }
    for (op, index) in [(5, 1), (6, 1), (7, 1), (8, 1)] {
        inputs.push(Packet::new(
            3,
            0,
            &[fail(create(1, 3), op, index), release(1), release(0)],
        ));
    }
    inputs.push(Packet::new(
        4,
        0,
        &[fail(create(3, 4), 8, 3), create(3, 4), release(3)],
    ));

    // Reopen, every injected failure.
    for (op, index) in [(5, 1), (6, 1), (13, 1), (7, 1), (8, 1)] {
        inputs.push(Packet::new(
            2,
            0,
            &[
                create(0, 2),
                fail(create(1, 0), op, index),
                release(1),
                release(0),
            ],
        ));
    }

    // The open counter wraps in both directions. 255 successful opens
    // after the first leave the byte at 255 with the tables allocated; the
    // next open wraps it to 0. ReleaseJoy then wraps it back to 255 without
    // freeing anything, and CreateJoy takes the first-open path again over
    // the live tables, whose failure tail releases every open interface.
    inputs.push(Packet::live(
        1,
        255,
        &[create(0, 0), release(0), release(0), create(0, 0)],
    ));
    inputs.push(Packet::live(
        1,
        255,
        &[create(0, 0), create(0, 1), release(0)],
    ));
    inputs.push(Packet::live(
        2,
        255,
        &[create(1, 0), fail(create(0, 2), 1, 0), release(0)],
    ));
    inputs.push(Packet::live(
        1,
        0,
        &[release(0), create(0, 0), create(0, 1), release(0)],
    ));
    inputs.push(Packet::live(2, 1, &[release(1), release(1), release(0)]));

    // QueryJoy recounts without reallocating CreateJoy's tables. A lower
    // count still lets a negative index reach the second slot of the block.
    inputs.push(Packet::new(
        0,
        0,
        &[
            count_query(2),
            create(0, 2),
            create(1, 0),
            count_query(1),
            release(1),
            release(0x80000001),
            release(0),
        ],
    ));

    // Final release with some pointers already null.
    let mut partial = Packet::live(1, 1, &[release(0), release(0)]);
    partial.globals[3] = 0;
    partial.globals[6..].copy_from_slice(&[0; 4]);
    inputs.push(partial);
    let mut no_devices = Packet::live(1, 1, &[release(0)]);
    no_devices.globals[4] = 0;
    inputs.push(no_devices);
    let mut no_devices = Packet::live(1, 1, &[release(u32::MAX)]);
    no_devices.globals[5] = 0;
    inputs.push(no_devices);

    // QueryJoy while a device is open.
    inputs.push(Packet::new(
        2,
        0,
        &[create(0, 2), caps_query(1, 1), release(0)],
    ));
    inputs.push(Packet::new(
        2,
        0,
        &[create(0, 2), caps_query(1, 1), create(1, 2), release(1)],
    ));
    inputs.push(Packet::new(
        2,
        0,
        &[create(0, 2), fail(caps_query(0, 0), 1, 0), create(0, 0)],
    ));
    inputs.push(Packet::new(
        0,
        0,
        &[count_query(2), create(0, 2), count_query(2), create(0, 0)],
    ));

    // QueryJoy keeps the freed GUID table address at 0x6378.
    inputs.push(Packet::new(
        0,
        0,
        &[
            caps_query(0, 0),
            fail(caps_query(0, 0), 1, 0),
            caps_query(0, 0),
            fail(create(u32::MAX, 0), 1, 0),
        ],
    ));
    inputs.push(Packet::new(
        1,
        0,
        &[caps_query(0, 1), fail(caps_query(0, 0), 1, 0)],
    ));
    inputs
}

#[test]
#[ignore = "requires GOG Joystick.dll and the x86 oracle"]
fn create_and_release_match_original_dll() {
    compare(vectors());
}

#[test]
fn packets_round_trip() {
    for packet in vectors() {
        let bytes = packet.bytes();
        assert_eq!(Packet::read(&bytes).bytes(), bytes);
    }
}

#[test]
fn world3d_lifecycle_opens_one_device_without_cooperative_level() {
    let mut packet = Packet::new(0, 0, &[count_query(2), create(0, 2), release(0)]);
    assert_eq!(run(&mut packet), 3);
    let [query, open, close] = [packet.step[0], packet.step[1], packet.step[2]];
    assert_eq!(query[1], 2);
    assert_eq!(open[7..10], [1, 0, 21]);
    assert_eq!(open[10..], [0, 0x400000, 0xbbaa0201, 10, 2, 3, 1, 5, 6, 4]);
    assert_eq!(close[10..], [0, 0x400000, 0xbbaa0200, 0, 0, 0, 0, 0, 0, 0]);
    assert!(packet.events[..open[9] as usize]
        .iter()
        .all(|event| event[0] != 13));
    assert_eq!(
        packet.events[3..21],
        [
            [1, 0x400000, 0x700, 0],
            [3, 0x60, 32, 0],
            [4, 0x101, 0, 0],
            [3, 0x60, 88, 0],
            [4, 0x104, 0, 0],
            [3, 0x60, 160, 0],
            [4, 0x105, 0, 0],
            [3, 0x60, 160, 0],
            [4, 0x106, 0, 0],
            [2, 4, 1, 1],
            [3, 0x60, 8, 0],
            [4, 0x102, 0, 0],
            [3, 0x60, 8, 0],
            [4, 0x103, 0, 0],
            [5, 0, 0x11110100, 0],
            [6, 0, 0x51a0, 0],
            [7, 0, 0x53a0, 0],
            [8, 0, 44, 0],
        ]
    );
    let opened = &packet.after[1];
    assert_eq!(opened.current[..160], [0; 160]);
    assert_eq!(opened.current[160..], [0xa5; 160]);
    assert_eq!(opened.caps[0][..2], [44, 0xc0000001]);
    assert_eq!(
        opened.guids[..2],
        [
            [0x11110100, 0x22220100, 0x33330100, 0x44440100],
            [0x11110101, 0x22220101, 0x33330101, 0x44440101],
        ]
    );
    // ReleaseJoy hands GlobalHandle the pointer and the other two calls the
    // handle; its EAX is the GlobalFree result for 0x6380.
    assert_eq!(close[7..9], [0x106, 0]);
    assert_eq!(
        packet.events[21..27],
        [
            [9, 30, 0, 0],
            [9, 20, 0, 0],
            [10, 2, 0, 0],
            [11, 0x102, 0, 0],
            [10, 2, 0, 0],
            [12, 0x102, 0, 0],
        ]
    );
}

#[test]
fn open_counter_wraps_in_both_directions_and_keeps_the_tables() {
    let mut packet = Packet::live(1, 255, &[create(0, 0), release(0), create(0, 0)]);
    assert_eq!(run(&mut packet), 3);
    assert_eq!(packet.step[0][7], 1);
    assert_eq!(packet.step[0][12], 0xbbaa0100);
    // AL holds the new counter over the device Release result.
    assert_eq!(packet.step[1][7], 0x5e1e14ff);
    assert_eq!(
        packet.step[1][10..],
        [0, 0x400000, 0xbbaa01ff, 10, 2, 3, 1, 5, 6, 4]
    );
    assert_eq!(packet.step[2][7], 1);
    assert_eq!(packet.step[2][12], 0xbbaa0100);
    let reopen = packet.step[1][9] as usize;
    assert_eq!(
        packet.events[reopen..reopen + 5],
        [
            [5, 0, GUARD, 0],
            [6, 0, 0x51a0, 0],
            [13, 0, WINDOW, 5],
            [7, 0, 0x53a0, 0],
            [8, 0, 44, 0],
        ]
    );
}

#[test]
fn failure_tail_faults_on_the_null_interface_table() {
    let mut packet = Packet::new(3, 0, &[fail(create(1, 3), 4, 3), release(1)]);
    assert_eq!(run(&mut packet), 1);
    assert_eq!(packet.step[0][7..9], [0, 0x16cf]);
    let mut packet = Packet::new(3, 0, &[fail(create(1, 3), 4, 2)]);
    assert_eq!(run(&mut packet), 1);
    assert_eq!(packet.step[0][7..9], [0, 0x16ea]);
}

#[test]
#[should_panic(expected = "Joystick.dll RVA 0x1613")]
fn negative_index_stops_before_create_device() {
    let mut packet = Packet::new(0, 0, &[create(u32::MAX, 0)]);
    run(&mut packet);
}

#[test]
#[should_panic(expected = "Joystick.dll RVA 0x198f")]
fn negative_release_stops_before_the_interface_table() {
    let mut packet = Packet::live(1, 1, &[release(u32::MAX)]);
    run(&mut packet);
}

#[test]
fn wrapped_negative_index_addresses_the_same_slot() {
    let mut direct = Packet::new(3, 0, &[create(1, 3), create(2, 0), release(1)]);
    let mut wrapped = Packet::new(
        3,
        0,
        &[
            create(0x80000001, 3),
            create(0xc0000002, 0),
            release(0xc0000001),
        ],
    );
    assert_eq!(run(&mut direct), 3);
    assert_eq!(run(&mut wrapped), 3);
    for (a, b) in direct.step.iter().zip(&wrapped.step).take(3) {
        assert_eq!(a[3..], b[3..]);
    }
    assert_eq!(direct.events, wrapped.events);
    assert_eq!(direct.tables.caps, wrapped.tables.caps);
    assert_eq!(direct.tables.devices, wrapped.tables.devices);
    assert_eq!(direct.tables.extended, wrapped.tables.extended);
}

#[test]
#[should_panic(expected = "Joystick.dll RVA 0x1613")]
fn wrapped_index_beyond_the_count_stops_before_create_device() {
    let mut packet = Packet::new(3, 0, &[create(0x80000003, 3)]);
    run(&mut packet);
}

#[test]
#[should_panic(expected = "Joystick.dll RVA 0x198f")]
fn wrapped_release_beyond_the_count_stops_before_the_interface_table() {
    let mut packet = Packet::live(1, 1, &[release(0xc0000001)]);
    run(&mut packet);
}

/// A device plugged in between QueryJoy and CreateJoy: the second pass of
/// the first open reports more devices than the GUID block holds.
#[test]
#[should_panic(expected = "Joystick.dll RVA 0x1476")]
fn first_open_stops_at_the_guid_overflow() {
    let mut packet = Packet::new(1, 0, &[create(0, 2)]);
    run(&mut packet);
}

/// QueryJoy with capabilities while a device is open writes GUIDs from the
/// open count, past the block when every device is still attached.
#[test]
#[should_panic(expected = "Joystick.dll RVA 0x1476")]
fn caps_query_while_open_stops_at_the_guid_overflow() {
    let mut packet = Packet::new(2, 0, &[create(0, 2), caps_query(1, 2)]);
    run(&mut packet);
}

/// QueryJoy raised the count after CreateJoy allocated one-entry tables:
/// ReleaseJoy reads the second entry past the end of the block.
#[test]
#[should_panic(expected = "Joystick.dll RVA 0x198f: entry 0x1 lies past the end")]
fn release_after_a_recount_stops_past_the_block() {
    let mut packet = Packet::new(
        0,
        0,
        &[count_query(1), create(0, 1), count_query(2), release(1)],
    );
    run(&mut packet);
}

/// The error tail of QueryJoy reads CreateJoy's tables with the new count.
#[test]
#[should_panic(expected = "Joystick.dll RVA 0x135f: entry 0x1 lies past the end")]
fn query_tail_after_a_recount_stops_past_the_block() {
    let mut packet = Packet::new(
        0,
        0,
        &[
            count_query(1),
            create(0, 1),
            count_query(2),
            fail(caps_query(0, 0), 1, 0),
        ],
    );
    run(&mut packet);
}

/// After the counter wrapped to zero, a recount and a failed first open:
/// the failure tail reads the old one-entry tables with the new count.
#[test]
#[should_panic(expected = "Joystick.dll RVA 0x16cf: entry 0x1 lies past the end")]
fn create_tail_after_a_recount_stops_past_the_block() {
    let mut packet = Packet::live(
        1,
        255,
        &[create(0, 0), count_query(2), fail(create(0, 2), 1, 0)],
    );
    run(&mut packet);
}
