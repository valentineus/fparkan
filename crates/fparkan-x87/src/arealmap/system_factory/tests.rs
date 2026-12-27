use super::*;
use crate::arealmap::arrays::player_rows::PlayerRowCall;

const IMAGE: u32 = 0x1000_0000;
const ALLOCATION: u32 = 0x2000;
const SOURCE: u32 = 0x8000;
const RECORD: [u32; 6] = [0xe06d7363, 1, 3, 0x19930520, SOURCE, IMAGE + 0x3a53c];
const CALL: SystemFactoryCall = SystemFactoryCall {
    load: SystemLoadCall {
        rows: PlayerRowCall {
            image: IMAGE,
            exception: 0x7000,
            seh: 0,
        },
        grid_exception: 0x7100,
        cursor_slot: 0x7200,
        log_number_slot: 0x7204,
        link_scratch: 0x7300,
        label_scratch: 0x7400,
        exception_frame: SystemExceptionFrame {
            object: 0x7500,
            summary: 0x7700,
            detail: 0x7900,
        },
    },
    exception_frame: SystemExceptionFrame {
        object: 0x9000,
        summary: 0x9200,
        detail: 0x9400,
    },
};

#[derive(Clone, Copy)]
enum Fault {
    None,
    Constructor([u32; 6]),
    Loader(SystemLoadError),
}

struct Host {
    allocation: u32,
    constructed: u32,
    loaded: u32,
    fault: Fault,
    events: Vec<[u32; 4]>,
}

impl SystemExceptionFormatHost for Host {
    fn format_2e460(
        &mut self,
        _: &mut Heap,
        destination: u32,
        format: u32,
        args: &[u32],
        site: u32,
    ) {
        if args.len() == 2 {
            assert_eq!(args[1], CALL.exception_frame.object + 8);
        }
        self.events.push([
            site,
            destination,
            format,
            args.first().copied().unwrap_or(0),
        ]);
    }
}

impl SystemFactoryHost for Host {
    fn allocate_system(&mut self, _: &mut Heap, bytes: u32, site: u32) -> u32 {
        self.events.push([site, bytes, 0, 0]);
        self.allocation
    }

    fn delete_allocation(&mut self, _: &mut Heap, allocation: u32, site: u32) {
        self.events.push([site, allocation, 0, 0]);
    }

    fn construct_system(
        &mut self,
        _: &mut Heap,
        owner: u32,
        scene: u32,
        _: SystemLoadCall,
    ) -> Result<u32, [u32; 6]> {
        self.events.push([0x14489, owner, scene, 0]);
        match self.fault {
            Fault::Constructor(record) => Err(record),
            _ => Ok(self.constructed),
        }
    }

    fn load_system(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        owner: u32,
        mode: u32,
        name: u32,
        _: SystemLoadCall,
    ) -> Result<u32, SystemLoadError> {
        self.events.push([0x144a2, owner, mode, name]);
        match self.fault {
            Fault::Loader(error) => Err(error),
            _ => Ok(self.loaded),
        }
    }

    fn factory_error(&mut self, _: &mut Heap, message: u32, site: u32) {
        self.events.push([site, message, 0, 0]);
    }

    fn reset_format_2ce40(&mut self, heap: &mut Heap, logger: u32, site: u32) {
        self.events.push([site, logger, 0, 0]);
        heap.set_word(logger + 8, 0, 0x2ce40);
    }

    fn open_log_2d360(&mut self, _: &mut Heap, _: &mut X87Stack, logger: u32, site: u32) -> u32 {
        self.events.push([site, logger, 0, 0]);
        logger
    }

    fn log_text_2ced0(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        stream: u32,
        text: u32,
        site: u32,
    ) -> u32 {
        self.events.push([site, stream, text, 0]);
        stream
    }
}

fn host(fault: Fault) -> Host {
    Host {
        allocation: ALLOCATION,
        constructed: ALLOCATION,
        loaded: 1,
        fault,
        events: Vec::new(),
    }
}

fn invoke(host: &mut Host, heap: &mut Heap) -> Result<u32, SystemLoadError> {
    let mut stack = X87Stack::EMPTY;
    create_system_14440(heap, &mut stack, 7, 0x5000, 0x6000, CALL, host)
}

#[test]
fn allocation_load_and_return_follow_native_order() {
    for (allocation, constructed) in [(0, 0), (ALLOCATION, ALLOCATION), (ALLOCATION, 0x3000)] {
        for loaded in [0, 1, u32::MAX] {
            let mut host = host(Fault::None);
            host.allocation = allocation;
            host.constructed = constructed;
            host.loaded = loaded;
            assert_eq!(
                invoke(&mut host, &mut Heap::default()),
                Ok(if constructed == 0 { 0 } else { constructed + 8 })
            );
            let mut events = vec![[0x14470, 0x2ac, 0, 0]];
            if allocation != 0 {
                events.push([0x14489, allocation, 0x6000, 0]);
            }
            events.push([0x144a2, constructed, 7, 0x5000]);
            if loaded == 0 {
                events.push([0x144b0, IMAGE + 0x3d970, 0, 0]);
            }
            assert_eq!(host.events, events);
        }
    }
}

#[test]
fn native_exception_is_copied_formatted_logged_and_destroyed() {
    let frame = CALL.exception_frame;
    let logger = IMAGE + 0x43420;
    for fault in [
        Fault::Constructor(RECORD),
        Fault::Loader(SystemLoadError::Exception(RECORD)),
    ] {
        let mut heap = Heap::default();
        heap.blocks.insert(SOURCE, vec![0; 0x108 / 4]);
        heap.set_word(SOURCE + 4, 7, 0);
        heap.bytes_mut(SOURCE, 0)[8..14].copy_from_slice(b"native");
        heap.blocks
            .insert(frame.object, vec![0xa5a5_a5a5; 0x108 / 4]);
        heap.blocks.insert(logger, vec![u32::MAX; 3]);
        let mut host = host(fault);
        assert_eq!(invoke(&mut host, &mut heap), Ok(0));
        let mut expected = vec![[0x14470, 0x2ac, 0, 0], [0x14489, ALLOCATION, 0x6000, 0]];
        expected.push(match fault {
            Fault::Constructor(_) => [0x37b99, ALLOCATION, 0, 0],
            _ => [0x144a2, ALLOCATION, 7, 0x5000],
        });
        expected.extend([
            [0x2ca21, frame.summary, IMAGE + 0x3fe08, 7],
            [
                0x2ca4c,
                frame.detail,
                IMAGE + 0x3fe24,
                IMAGE + 0x3fab0 + 7 * 0x40,
            ],
            [0x144f5, logger, 0, 0],
            [0x14506, logger, 0, 0],
            [0x1450d, logger, IMAGE + 0x3d988, 0],
            [0x14531, logger, 0, 0],
            [0x14538, logger, IMAGE + 0x3d9c0, 0],
            [0x1453f, logger, frame.summary, 0],
            [0x14546, logger, IMAGE + 0x3d9d2, 0],
            [0x1454d, logger, frame.detail, 0],
        ]);
        assert_eq!(host.events, expected);
        assert_eq!(heap.word(frame.object, 0), IMAGE + 0x39be0);
        assert_eq!(heap.word(frame.object + 4, 0), 7);
        assert_eq!(&heap.bytes(frame.object, 0)[8..15], b"native\0");
        assert_eq!(heap.byte(frame.object + 0x107, 0), 0xa5);
        assert_eq!(heap.word(logger + 8, 0), 0);
    }
}

#[test]
fn other_exceptions_and_unported_calls_propagate() {
    let mut foreign = RECORD;
    foreign[5] += 4;
    for (fault, expected_last, error) in [
        (
            Fault::Constructor(foreign),
            [0x37b99, ALLOCATION, 0, 0],
            SystemLoadError::Exception(foreign),
        ),
        (
            Fault::Loader(SystemLoadError::Exception(foreign)),
            [0x144a2, ALLOCATION, 7, 0x5000],
            SystemLoadError::Exception(foreign),
        ),
        (
            Fault::Loader(SystemLoadError::Unported(0x1234)),
            [0x144a2, ALLOCATION, 7, 0x5000],
            SystemLoadError::Unported(0x1234),
        ),
    ] {
        let mut host = host(fault);
        assert_eq!(invoke(&mut host, &mut Heap::default()), Err(error));
        assert_eq!(host.events.last(), Some(&expected_last));
        assert!(!host.events.iter().any(|e| e[0] == 0x144f5));
    }
}

#[test]
#[ignore = "requires the GOG installation and the x86 factory oracle"]
fn factory_paths_match_native_oracle() {
    use std::{path::PathBuf, process::Command};
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let oracle = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_FACTORY_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-factory.exe")
        });
    let output = Command::new(oracle)
        .current_dir(&root)
        .arg(root.join("ArealMap.dll"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout)
        .contains("9 allocation/load paths and 2 MException paths passed"));
    allocation_load_and_return_follow_native_order();
    native_exception_is_copied_formatted_logged_and_destroyed();
}
