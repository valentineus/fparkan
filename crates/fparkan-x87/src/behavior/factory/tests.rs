use super::*;
use crate::behavior::log::LogText;

const IMAGE: u32 = 0x1000_0000;
const LOGGER: u32 = IMAGE + 0x67010;
const OBJECTS: [u32; 2] = [0x5000, 0x6000];
const TABLES: [u32; 2] = [0x9000, 0x9100];
const LOG_TABLE: u32 = 0x9200;
const METHODS: [u32; 2] = [0xa000, 0xa100];
const LOG_ENABLED: u32 = 0xb000;
const OBJECT_WORDS: usize = 0xc3c / 4;
const LOGGER_WORDS: usize = 0x140 / 4;
const RESPONSE_WORDS: usize = 2 + 20 + 2 * OBJECT_WORDS + LOGGER_WORDS;

fn fixture() -> Heap {
    let mut heap = Heap::default();
    for (i, address) in OBJECTS.into_iter().enumerate() {
        heap.blocks.insert(
            address,
            (0..OBJECT_WORDS)
                .map(|j| 0xa5a5_0000 ^ ((i as u32) << 12) ^ j as u32)
                .collect(),
        );
    }
    for (address, method) in [
        (TABLES[0], METHODS[0]),
        (TABLES[1], METHODS[1]),
        (LOG_TABLE, LOG_ENABLED),
    ] {
        let mut table = vec![0; 26];
        let slot = if address == LOG_TABLE { 0x18 } else { 0x64 };
        table[slot / 4] = method;
        heap.blocks.insert(address, table);
    }
    heap.blocks.insert(LOGGER, vec![0; LOGGER_WORDS]);
    heap.set_word(LOGGER, LOG_TABLE, 0);
    heap
}

struct Host {
    mode: u32,
    count: usize,
    events: [u32; 20],
    failure: Option<u32>,
}

impl Host {
    fn new(mode: u32) -> Self {
        Self {
            mode,
            count: 0,
            events: [0; 20],
            failure: None,
        }
    }

    fn event(&mut self, event: [u32; 5]) {
        assert!(self.count < 4);
        self.events[self.count * 5..self.count * 5 + 5].copy_from_slice(&event);
        self.count += 1;
    }

    fn boundary(&self, site: u32, receiver: u32, method: u32) -> Result<(), LogError> {
        if self.failure == Some(site) {
            Err(LogError::Dispatch {
                rva: site,
                receiver,
                method,
            })
        } else {
            Ok(())
        }
    }
}

impl LogHost for Host {
    fn call(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        receiver: u32,
        method: u32,
        args: &[u32],
        site: u32,
    ) -> Result<u32, LogError> {
        assert_eq!(
            (receiver, method, args, site),
            (LOGGER, LOG_ENABLED, &[][..], 0x45105)
        );
        self.event([4, receiver, 0, 0, 0]);
        self.boundary(site, receiver, method)?;
        Ok(0)
    }

    fn format_file(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: LogText<'_>,
        _: u32,
    ) -> Result<i32, LogError> {
        panic!("disabled log must not format a file")
    }
}

impl BehaviourFactoryHost for Host {
    fn allocate_4c6da(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        bytes: u32,
        site: u32,
    ) -> Result<u32, LogError> {
        assert_eq!(site, 0x2f46);
        self.event([0, bytes, 0, 0, 0]);
        self.boundary(site, 0, 0x4c6da)?;
        Ok(if self.mode == 0 { 0 } else { OBJECTS[0] })
    }

    fn construct_3600(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        allocation: u32,
        owner: u32,
        site: u32,
    ) -> Result<u32, LogError> {
        assert_eq!((allocation, site), (OBJECTS[0], 0x2f59));
        self.event([1, allocation, owner, 0, 0]);
        self.boundary(site, allocation, 0x3600)?;
        if self.mode == 1 {
            return Ok(0);
        }
        let object = OBJECTS[usize::from(self.mode == 5)];
        heap.set_word(object, TABLES[usize::from(self.mode >= 4)], 0);
        heap.set_word(object + 0x10, owner, 0);
        Ok(object)
    }

    fn initialize_64(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        object: u32,
        method: u32,
        args: [u32; 3],
        site: u32,
    ) -> Result<u32, LogError> {
        assert_eq!(site, 0x2f91);
        let kind = match method {
            m if m == METHODS[0] => 2,
            m if m == METHODS[1] => 3,
            _ => panic!("unexpected initializer {method:#x}"),
        };
        self.event([kind, object, args[0], args[1], args[2]]);
        self.boundary(site, object, method)?;
        heap.set_word(object + 0x14, args[1], 0);
        heap.set_word(object + 0x18, args[2], 0);
        if self.mode == 4 {
            heap.set_word(object, TABLES[0], 0);
        }
        Ok(if self.mode == 3 { 0 } else { 0xfedc_ba98 })
    }
}

fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), 16 + RESPONSE_WORDS * 4);
    let mut request = [0; 4];
    for (word, bytes) in request.iter_mut().zip(packet[..16].chunks_exact(4)) {
        *word = u32::from_le_bytes(bytes.try_into().unwrap());
    }
    let [mode, first, second, owner] = request;
    assert!(mode < 6);
    let mut heap = fixture();
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3f80_0000);
    let before = stack;
    let mut host = Host::new(mode);
    let result = create_behaviour_2f40(
        &mut heap, &mut stack, first, second, owner, IMAGE, &mut host,
    )
    .unwrap();
    assert_eq!(stack, before);
    let mut words = Vec::with_capacity(RESPONSE_WORDS);
    words.extend([result, host.count as u32]);
    words.extend(host.events);
    for (address, count) in [
        (OBJECTS[0], OBJECT_WORDS),
        (OBJECTS[1], OBJECT_WORDS),
        (LOGGER, LOGGER_WORDS),
    ] {
        for i in 0..count {
            words.push(heap.word(address + i as u32 * 4, 0));
        }
    }
    assert_eq!(words.len(), RESPONSE_WORDS);
    for (bytes, word) in packet[16..].chunks_exact_mut(4).zip(words) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn packet(mode: u32, first: u32, second: u32, owner: u32) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(16 + RESPONSE_WORDS * 4);
    for word in [mode, first, second, owner] {
        bytes.extend(word.to_le_bytes());
    }
    bytes.resize(16 + RESPONSE_WORDS * 4, 0);
    bytes
}

#[test]
fn allocation_constructor_and_initializer_paths() {
    for mode in 0..6 {
        let mut input = packet(mode, 0, u32::MAX, 0x7654_3210);
        run(&mut input);
        let result = u32::from_le_bytes(input[16..20].try_into().unwrap());
        assert_eq!(
            result,
            match mode {
                0 | 1 => 0,
                5 => OBJECTS[1] + 0xc,
                _ => OBJECTS[0] + 0xc,
            }
        );
    }
}

#[test]
fn errors_stop_at_the_current_boundary() {
    for (mode, site, events) in [
        (2, 0x2f46, 1),
        (2, 0x2f59, 2),
        (2, 0x2f91, 3),
        (0, 0x45105, 2),
    ] {
        let mut heap = fixture();
        let mut stack = X87Stack::EMPTY;
        let mut host = Host::new(mode);
        host.failure = Some(site);
        assert!(matches!(
            create_behaviour_2f40(&mut heap, &mut stack, 1, 2, 3, IMAGE, &mut host),
            Err(LogError::Dispatch { rva, .. }) if rva == site
        ));
        assert_eq!(host.count, events);
    }
}

#[test]
fn allocation_failure_logs_the_original_message_and_propagates_format_errors() {
    struct EnabledLog {
        calls: Vec<u32>,
        failed_format: bool,
    }
    const FILE: u32 = 0x9300;
    impl LogHost for EnabledLog {
        fn call(
            &mut self,
            _: &mut Heap,
            _: &mut X87Stack,
            receiver: u32,
            method: u32,
            args: &[u32],
            _: u32,
        ) -> Result<u32, LogError> {
            assert_eq!(receiver, LOGGER);
            let slot = method - LOG_ENABLED;
            self.calls.push(slot);
            if slot == 4 {
                assert_eq!(args, [FILE]);
            } else {
                assert!(args.is_empty());
            }
            Ok(match slot {
                0x18 => 1,
                0 => FILE,
                4 | 0x14 => 0,
                _ => panic!("slot {slot:#x}"),
            })
        }

        fn format_file(
            &mut self,
            _: &mut Heap,
            _: &mut X87Stack,
            file: u32,
            format: u32,
            text: LogText<'_>,
            _: u32,
        ) -> Result<i32, LogError> {
            assert_eq!(
                (file, format, text),
                (0x1234, IMAGE + 0x63b80, LogText::Address(IMAGE + 0x5d380))
            );
            self.calls.push(0x100);
            Ok(if self.failed_format { -1 } else { 0 })
        }
    }
    impl BehaviourFactoryHost for EnabledLog {
        fn allocate_4c6da(
            &mut self,
            _: &mut Heap,
            _: &mut X87Stack,
            size: u32,
            _: u32,
        ) -> Result<u32, LogError> {
            assert_eq!(size, 0xc3c);
            Ok(0)
        }
        fn construct_3600(
            &mut self,
            _: &mut Heap,
            _: &mut X87Stack,
            _: u32,
            _: u32,
            _: u32,
        ) -> Result<u32, LogError> {
            panic!("allocation failed")
        }
        fn initialize_64(
            &mut self,
            _: &mut Heap,
            _: &mut X87Stack,
            _: u32,
            _: u32,
            _: [u32; 3],
            _: u32,
        ) -> Result<u32, LogError> {
            panic!("allocation failed")
        }
    }
    for failed_format in [false, true] {
        let mut heap = fixture();
        for slot in [0, 4, 0x14, 0x18] {
            heap.set_word(LOG_TABLE + slot, LOG_ENABLED + slot, 0);
        }
        heap.blocks.insert(FILE, vec![0; 3]);
        heap.set_word(FILE + 4, 0x1234, 0);
        heap.set_word(FILE + 8, 1, 0);
        let mut host = EnabledLog {
            calls: Vec::new(),
            failed_format,
        };
        let mut stack = X87Stack::EMPTY;
        let result = create_behaviour_2f40(&mut heap, &mut stack, 1, 2, 3, IMAGE, &mut host);
        if failed_format {
            assert_eq!(
                result,
                Err(LogError::UnportedException {
                    rva: 0x4c285,
                    code: 7,
                    message: IMAGE + 0x63bbc
                })
            );
            assert_eq!(host.calls, [0x18, 0x14, 0, 0x100]);
        } else {
            assert_eq!(result, Ok(0));
            assert_eq!(host.calls, [0x18, 0x14, 0, 0x100, 4]);
        }
    }
}

#[test]
#[ignore = "requires x86 GOG Behavior.dll and the standalone oracle"]
fn generated_factory_matches_original() {
    use crate::{oracle, property};
    use proptest::prelude::*;
    use std::path::PathBuf;
    use std::process::Command;

    let exe =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/oracle/behavior_factory.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let values = prop_oneof![Just(0), Just(u32::MAX), Just(0x8000_0000), any::<u32>()];
    property::compare(
        "Behavior.dll RVA 0x2f40",
        property::seed(0x2f40),
        256,
        (0_u32..6, values.clone(), values.clone(), values),
        |(mode, first, second, owner)| packet(mode, first, second, owner),
        |inputs| {
            let mut command = Command::new(&exe);
            command.arg(root.join("Behavior.dll"));
            oracle::standalone_results(command, 16, RESPONSE_WORDS * 4, inputs)
        },
        run,
    );
}
