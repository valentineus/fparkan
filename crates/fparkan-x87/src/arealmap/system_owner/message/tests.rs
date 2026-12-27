use super::*;
use crate::arealmap::arrays::player_rows::PlayerRowMemory;
use crate::arealmap::system_height::{SystemHeightHost, SystemHeightLocal};
use crate::arealmap::system_rebuild::SystemRebuildHost;
use crate::arealmap::system_resource::{SystemExceptionFormatHost, SystemExceptionFrame};
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const SYSTEM: u32 = 0x4000;
const SCENE: u32 = 0x5000;
const TABLE: u32 = 0x6000;
const OUTER: u32 = 0x7000;
const WORLD: u32 = 0x8000;
const QUEUE: u32 = 0x9000;
const ERROR_RESULT: u32 = 0x7654_3210;

struct Host {
    mode: u32,
    events: Vec<[u32; 10]>,
}

fn call() -> SystemMessageCall {
    SystemMessageCall {
        image: IMAGE,
        exception: 0,
        catch: SystemExceptionFrame {
            object: 0,
            summary: 0,
            detail: 0,
        },
        corners: [0; 24],
    }
}

// These tests exercise the binding branch only.
impl PlayerRowMemory for Host {
    fn allocate(&mut self, _: &mut Heap, _: u32, _: u32) -> u32 {
        unreachable!()
    }
    fn delete(&mut self, _: &mut Heap, _: u32, _: u32) -> u32 {
        unreachable!()
    }
}

impl SystemHeightHost for Host {
    fn height_log(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
    ) -> u32 {
        unreachable!()
    }
    fn terrain_height(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: &mut SystemHeightLocal,
        _: u32,
    ) -> u32 {
        unreachable!()
    }
}

impl SystemRebuildHost for Host {
    fn area_count(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32, _: u32, _: u32) -> u32 {
        unreachable!()
    }
    fn area_row(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32, _: u32, _: u32, _: u32) -> u32 {
        unreachable!()
    }
    fn log(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32, _: u32, _: u32, _: u32) -> u32 {
        unreachable!()
    }
}

impl SystemExceptionFormatHost for Host {
    fn format_2e460(&mut self, _: &mut Heap, _: u32, _: u32, _: &[u32], _: u32) {
        unreachable!()
    }
}

impl SystemBoundsHost for Host {
    fn query_bounds(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
        _: &mut [u32; 24],
        _: u32,
    ) -> u32 {
        unreachable!()
    }
    fn reset_format(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32, _: u32) {
        unreachable!()
    }
}

fn fields(heap: &Heap) -> [u32; 4] {
    [0xc, 0x10, 0x14, 0x18].map(|offset| heap.word(SYSTEM + offset, 0))
}

impl Host {
    fn event(&mut self, heap: &Heap, kind: u32, site: u32, args: [u32; 4]) {
        let mut event = [kind, site, args[0], args[1], args[2], args[3], 0, 0, 0, 0];
        event[6..].copy_from_slice(&fields(heap));
        self.events.push(event);
    }
}

impl SystemMessageHost for Host {
    fn query_scene(
        &mut self,
        heap: &mut Heap,
        scene: u32,
        table: u32,
        id: u32,
        out: u32,
        site: u32,
    ) -> u32 {
        self.event(heap, 1, site, [scene, table, id, out]);
        if self.mode >= 2 {
            heap.set_word(out, if self.mode == 3 { 0 } else { OUTER }, 0);
        }
        if self.mode <= 2 {
            0
        } else {
            0x8000_0000
        }
    }

    fn get_world(&mut self, heap: &mut Heap, site: u32) -> u32 {
        self.event(heap, 2, site, [0; 4]);
        if self.mode == 4 {
            0
        } else {
            WORLD
        }
    }

    fn get_queue(&mut self, heap: &mut Heap, site: u32) -> u32 {
        self.event(heap, 3, site, [0; 4]);
        if self.mode == 5 {
            0
        } else {
            QUEUE
        }
    }

    fn process_error(&mut self, heap: &mut Heap, message: u32, site: u32) -> u32 {
        self.event(heap, 4, site, [message, 0, 0, 0]);
        ERROR_RESULT
    }
}

fn run(mode: u32, secondary: bool) -> (Heap, u32, Host) {
    let mut heap = Heap::default();
    let mut words = vec![0xcccc_cccc; 0x2ac / 4];
    words[3] = if mode == 0 { 0 } else { SCENE };
    words[4] = 0xaaaa_0010;
    words[5] = 0xaaaa_0014;
    words[6] = 0xaaaa_0018;
    heap.blocks.insert(SYSTEM, words);
    heap.blocks.insert(SCENE, vec![TABLE]);
    let mut host = Host {
        mode,
        events: Vec::new(),
    };
    let mut stack = X87Stack::EMPTY;
    let result = if secondary {
        system_secondary_message_2b0b0(&mut heap, &mut stack, SYSTEM + 4, 4, 0, call(), &mut host)
    } else {
        system_message_1fe00(&mut heap, &mut stack, SYSTEM, 4, 0, call(), &mut host)
    }
    .unwrap();
    (heap, result, host)
}

fn result_bytes() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut word = |value: u32| bytes.extend_from_slice(&value.to_le_bytes());
    for mode in 0..=6 {
        for secondary in [false, true] {
            let (heap, result, host) = run(mode, secondary);
            for value in [mode, u32::from(secondary), result] {
                word(value);
            }
            for offset in (0..0x2ac).step_by(4) {
                word(heap.word(SYSTEM + offset, 0));
            }
            word(host.events.len() as u32);
            for event in host.events {
                for value in event {
                    word(value);
                }
            }
        }
    }
    bytes
}

#[test]
fn binding_writes_only_after_each_call_and_preserves_failed_fields() {
    let (heap, result, host) = run(0, true);
    assert_eq!(result, ERROR_RESULT);
    assert_eq!(host.events[0][2], IMAGE + 0x3eea8);
    assert_eq!(fields(&heap), [0, 0xaaaa_0010, 0xaaaa_0014, 0xaaaa_0018]);
    let (heap, _, host) = run(2, true);
    assert_eq!(fields(&heap), [SCENE, OUTER, 0xaaaa_0014, 0xaaaa_0018]);
    assert_eq!(host.events[1][2], IMAGE + 0x3eec8);
    let (heap, _, host) = run(4, true);
    assert_eq!(fields(&heap), [SCENE, OUTER, 0xaaaa_0014, 0]);
    assert_eq!(host.events[2][2], IMAGE + 0x3eefc);
    let (heap, result, host) = run(5, true);
    assert_eq!(result, ERROR_RESULT);
    assert_eq!(fields(&heap), [SCENE, OUTER, 0, WORLD]);
    assert_eq!(host.events[3][2], IMAGE + 0x3ef28);
    let (heap, result, host) = run(6, true);
    assert_eq!(result, QUEUE);
    assert_eq!(fields(&heap), [SCENE, OUTER, QUEUE, WORLD]);
    assert_eq!(
        host.events.iter().map(|e| e[1]).collect::<Vec<_>>(),
        [0x1fe93, 0x1fea0, 0x1feb3]
    );
}

#[test]
fn unsupported_messages_leave_state_untouched() {
    let (mut heap, _, mut host) = run(0, false);
    let before = fields(&heap);
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        system_message_1fe00(&mut heap, &mut stack, SYSTEM, 0x66, 1, call(), &mut host),
        Err(SystemMessageError::Unported(0x1fe33))
    );
    assert_eq!(
        system_message_1fe00(&mut heap, &mut stack, SYSTEM, 0x67, 0, call(), &mut host),
        Err(SystemMessageError::Unported(0x1fe33))
    );
    assert_eq!(fields(&heap), before);
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and x86 system-message oracle"]
fn binding_matches_native_dispatch_and_secondary_thunk() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let oracle = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_MESSAGE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-message.exe")
        });
    let native = Command::new(oracle)
        .arg(root.join("ArealMap.dll"))
        .current_dir(&root)
        .output()
        .expect("launch native System message oracle");
    assert!(
        native.status.success(),
        "native oracle: {} {}",
        native.status,
        String::from_utf8_lossy(&native.stderr)
    );
    let actual = result_bytes();
    assert_eq!(actual.len(), native.stdout.len());
    if let Some(offset) = actual.iter().zip(&native.stdout).position(|(a, b)| a != b) {
        panic!(
            "native System message byte {offset:#x}: expected {:02x}, got {:02x}",
            native.stdout[offset], actual[offset]
        );
    }
}
