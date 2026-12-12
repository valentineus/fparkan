use super::{
    enum_joy,
    query::{query_joy, QueryApi, QueryState},
};

const GUARD: u32 = 0xa5a5a5a5;
const E_FAIL: u32 = 0x80004005;
const WORDS: usize = 1254;
const EVENTS: usize = 1062;

fn instance(index: u32) -> [u32; 5] {
    [
        0x244,
        0x11110000 + index,
        0x22220000 + index,
        0x33330000 + index,
        0x44440000 + index,
    ]
}

fn packet(mode: u32, arg: u32, enumerated: u32, count: u32, cursor: u32) -> [u32; WORDS] {
    let mut words = [GUARD; WORDS];
    words[..15].copy_from_slice(&[
        mode,
        arg,
        enumerated,
        0,
        0,
        E_FAIL,
        0,
        0,
        0x12345678,
        0x400000,
        0xbbaa0000 | (count << 8) | cursor,
        0,
        0,
        0,
        0,
    ]);
    words
}

fn fail(mut words: [u32; WORDS], op: u32, index: u32, code: u32) -> [u32; WORDS] {
    words[3..6].copy_from_slice(&[op, index, code]);
    words
}

struct Api<'a> {
    enumerated: u32,
    failure: [u32; 3],
    events: &'a mut [[u32; 4]],
    calls: usize,
    allocated: u32,
    /// Bytes requested for the blocks with ids 1..=3.
    sizes: [u32; 3],
    devices: u32,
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
        assert!(context <= 1);
        self.log(2, kind, context, flags);
        for i in 0..self.enumerated {
            assert_eq!(callback(&instance(i)), 1);
        }
        self.reply(2, 0)
    }

    fn allocate<T: Copy + Default>(&mut self, flags: u32, size: u32, memory: &mut [T]) -> u32 {
        self.log(3, flags, size, 0);
        self.allocated += 1;
        assert!(self.allocated <= 3);
        assert!(size <= if self.allocated == 1 { 4096 } else { 16 });
        assert_eq!(std::mem::size_of_val(memory), size as usize);
        if self.reply(3, self.allocated) != 0 {
            return 0;
        }
        self.sizes[self.allocated as usize - 1] = size;
        // GMEM_ZEROINIT, as in the C++ harness's GlobalAlloc.
        if flags & 0x40 != 0 {
            memory.fill(T::default());
        }
        self.allocated
    }

    fn lock(&mut self, handle: u32) -> u32 {
        self.log(4, handle, 0, 0);
        if self.reply(4, handle) == 0 {
            handle
        } else {
            0
        }
    }

    fn handle(&mut self, ptr: u32) -> u32 {
        assert!(ptr <= 3);
        self.log(10, ptr, 0, 0);
        ptr
    }

    fn unlock(&mut self, handle: u32) -> u32 {
        self.log(11, handle, 0, 0);
        0
    }

    fn free(&mut self, handle: u32) -> u32 {
        self.log(12, handle, 0, 0);
        0
    }

    fn device(&mut self, input: u32, guid: &[u32; 4], out: &mut u32, outer: u32) -> u32 {
        assert_eq!(input, 10);
        let index = self.devices;
        self.devices += 1;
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
        self.log(8, index, out[0], 0);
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
            1..=3 => self.sizes[ptr as usize - 1],
            _ => 0,
        }
    }

    fn release(&mut self, object: u32) -> u32 {
        self.log(9, object, 0, 0);
        0
    }
}

fn run_words(words: &mut [u32; WORDS]) -> u32 {
    let (header, tail) = words.split_at_mut(8);
    let (globals, tail) = tail.split_at_mut(10);
    let (caps, tail) = tail.split_at_mut(12);
    let (guids, tail) = tail.split_at_mut(1024);
    let (devices, tail) = tail.split_at_mut(4);
    let (extended, events) = tail.split_at_mut(4);
    let guids = guids.as_chunks_mut::<4>().0;

    let mode = header[0];
    if mode >= 2 {
        return enum_joy(&mut globals[2], &instance(0), (mode == 3).then_some(guids));
    }

    let mut api = Api {
        enumerated: header[2],
        failure: header[3..6].try_into().unwrap(),
        events: events.as_chunks_mut::<4>().0,
        calls: 0,
        allocated: 0,
        sizes: [0; 3],
        devices: 0,
    };
    let caps = (mode == 1).then(|| (&mut caps[..11]).try_into().unwrap());
    let mut state = QueryState {
        globals: globals.try_into().unwrap(),
        guids,
        devices,
        extended,
    };
    let result = query_joy(&mut state, &mut header[1], caps, &mut api);
    header[7] = api.calls as u32;
    match result {
        Ok(eax) => eax,
        Err(fault) => {
            header[6] = fault;
            0
        }
    }
}

fn compare(rva: u32, inputs: Vec<[u32; WORDS]>) {
    let inputs: Vec<Vec<u8>> = inputs
        .into_iter()
        .map(|words| words.into_iter().flat_map(u32::to_le_bytes).collect())
        .collect();
    crate::oracle::compare_abi("Joystick.dll", rva, 0x6360, "joyquery", &inputs, |bytes| {
        let (chunks, []) = bytes.as_chunks_mut::<4>() else {
            panic!("malformed Joystick.dll query packet");
        };
        assert_eq!(chunks.len(), WORDS);
        let mut words = std::array::from_fn(|i| u32::from_le_bytes(chunks[i]));
        let eax = run_words(&mut words);
        for (chunk, word) in chunks.iter_mut().zip(words) {
            *chunk = word.to_le_bytes();
        }
        eax
    });
}

#[test]
#[ignore = "requires GOG Joystick.dll and the x86 oracle"]
fn query_matches_original_dll() {
    let mut inputs: Vec<_> = [0, 1, 3, 255, 256]
        .map(|n| packet(0, 0xaabbccdd, n, 99, 7))
        .into();
    for op in [1, 2] {
        inputs.push(fail(packet(0, 0x12345678, 2, 2, 0), op, 0, 1));
    }
    for (count, arg) in [
        (0, 0),
        (1, 0),
        (3, 0),
        (3, 1),
        (3, 2),
        (3, 3),
        (3, u32::MAX),
    ] {
        inputs.push(packet(1, arg, count, count, 0));
    }
    for (op, index) in [
        (1, 0),
        (2, 0),
        (3, 1),
        (3, 2),
        (3, 3),
        (4, 1),
        (4, 2),
        (4, 3),
        (5, 1),
        (6, 1),
        (7, 1),
        (8, 1),
    ] {
        inputs.push(fail(packet(1, 1, 3, 3, 0), op, index, E_FAIL));
    }
    for (op, index) in [(1, 0), (2, 0), (3, 1), (4, 2), (4, 3)] {
        inputs.push(fail(packet(1, 1, 0, 0, 0), op, index, E_FAIL));
    }
    inputs.extend([
        packet(1, 2, 2, 3, 1),
        packet(1, 0, 0, 3, 0),
        fail(packet(1, 0, 1, 1, 0), 7, 0, 1),
    ]);
    compare(0x1000, inputs);
}

#[test]
#[ignore = "requires GOG Joystick.dll and the x86 oracle"]
fn enum_matches_original_dll() {
    let mut inputs = Vec::new();
    for mode in [2, 3] {
        for (cursor, count) in [(0, 0), (0, 255), (255, 0), (255, 255), (2, 3)] {
            inputs.push(packet(mode, 0, 0, count, cursor));
        }
    }
    compare(0x1440, inputs);
}

#[test]
fn enum_wraps_both_counters_and_writes_the_last_guid() {
    let instance = instance(0);
    let mut counter = 0xbbaaffff;
    let mut guids = [[GUARD; 4]; 256];
    assert_eq!(enum_joy(&mut counter, &instance, None), 1);
    assert_eq!(counter, 0xbbaa00ff);
    assert_eq!(enum_joy(&mut counter, &instance, Some(&mut guids)), 1);
    assert_eq!(counter, 0xbbaa0000);
    assert_eq!(guids[255], [0x11110000, 0x22220000, 0x33330000, 0x44440000]);
    assert_eq!(guids[..255], [[GUARD; 4]; 255]);
}

#[test]
fn count_query_wraps_without_allocating() {
    let mut words = packet(0, 0xaabbccdd, 256, 99, 7);
    assert_eq!(run_words(&mut words), 1);
    assert_eq!(words[1], 0);
    assert_eq!(words[10], 0xbbaa0007);
    assert_eq!(words[7], 3);
    assert_eq!(
        &words[EVENTS..EVENTS + 12],
        &[1, 0x400000, 0x700, 0, 2, 4, 0, 1, 9, 10, 0, 0],
    );
    assert_eq!(words[18..EVENTS], [GUARD; EVENTS - 18]);
}

#[test]
fn caps_query_preserves_call_order_and_ignores_format_error() {
    let mut success = packet(1, 1, 3, 3, 0);
    assert_eq!(run_words(&mut success), 1);
    assert_eq!(success[6..8], [0, 32]);
    assert_eq!(success[11..15], [0, 0, 0, 1]);
    assert_eq!(success[18], 44);
    assert_eq!(
        success[19..29],
        std::array::from_fn::<_, 10, _>(|i| 0xc0000101 + i as u32)
    );
    assert_eq!(
        success[EVENTS..EVENTS + 128].as_chunks::<4>().0,
        [
            [1, 0x400000, 0x700, 0],
            [3, 0x60, 48, 0],
            [4, 1, 0, 0],
            [2, 4, 1, 1],
            [3, 0x60, 12, 0],
            [4, 2, 0, 0],
            [3, 0x60, 12, 0],
            [4, 3, 0, 0],
            [5, 0, 0x11110000, 0],
            [6, 0, 0x51a0, 0],
            [7, 0, 0x53a0, 0],
            [5, 1, 0x11110001, 0],
            [6, 1, 0x51a0, 0],
            [7, 1, 0x53a0, 0],
            [8, 1, 44, 0],
            [9, 30, 0, 0],
            [9, 20, 0, 0],
            [9, 31, 0, 0],
            [9, 21, 0, 0],
            [10, 2, 0, 0],
            [11, 2, 0, 0],
            [10, 2, 0, 0],
            [12, 2, 0, 0],
            [10, 3, 0, 0],
            [11, 3, 0, 0],
            [10, 3, 0, 0],
            [12, 3, 0, 0],
            [9, 10, 0, 0],
            [10, 1, 0, 0],
            [11, 1, 0, 0],
            [10, 1, 0, 0],
            [12, 1, 0, 0],
        ],
    );

    let mut bad_format = fail(packet(1, 1, 3, 3, 0), 7, 1, E_FAIL);
    assert_eq!(run_words(&mut bad_format), 1);
    assert_eq!(bad_format[6..], success[6..]);

    let mut bad_caps = fail(packet(1, 1, 3, 3, 0), 8, 1, E_FAIL);
    assert_eq!(run_words(&mut bad_caps), 0);
    assert_eq!(bad_caps[6..8], [0, 32]);
    assert_eq!(bad_caps[8], E_FAIL);
    assert_eq!(bad_caps[11..15], [0; 4]);
    assert_eq!(bad_caps[18], 44);
    assert_eq!(bad_caps[19..29], [0; 10]);
    assert_eq!(bad_caps[EVENTS..], success[EVENTS..]);
}

#[test]
#[should_panic(expected = "Joystick.dll RVA 0x1476")]
fn second_pass_with_more_devices_stops_at_the_heap_overflow() {
    // The first pass counted two devices; the second reports three. The
    // original writes the third GUID past its 32-byte GlobalAlloc block.
    let mut words = packet(1, 0, 3, 2, 0);
    run_words(&mut words);
}

#[test]
fn cleanup_faults_at_the_original_null_table_reads() {
    for (op, index, fault, calls, pointers) in [
        (1, 0, 0x135f, 1, [0, 0, 0, 0]),
        (4, 2, 0x137a, 8, [10, 0, 3, 1]),
        (4, 3, 0x135f, 8, [10, 2, 0, 1]),
    ] {
        let mut words = fail(packet(1, 1, 3, 3, 0), op, index, E_FAIL);
        assert_eq!(run_words(&mut words), 0, "failure at {op}/{index}");
        assert_eq!(words[6..8], [fault, calls], "failure at {op}/{index}");
        assert_eq!(words[11..15], pointers, "failure at {op}/{index}");
    }
}
