use super::*;
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const SYSTEM: u32 = 0x4000;
const TERRAIN: u32 = 0x5000;
const TABLE: u32 = 0x6000;
const METHOD: u32 = 0x7000;

struct Host {
    log_flags: u32,
    query_flags: u32,
    result: u32,
    output: u32,
    observed: [u32; 16],
    events: Vec<[u32; 4]>,
}

fn set_flags(stack: &mut X87Stack, flags: u32) {
    stack.status = (stack.status & !0x3f) | flags as u16;
}

fn append_word(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

impl SystemHeightHost for Host {
    fn height_log(
        &mut self,
        _heap: &mut Heap,
        stack: &mut X87Stack,
        rva: u32,
        receiver: u32,
        argument: u32,
        site: u32,
    ) -> u32 {
        self.events.push([rva, site, receiver, argument]);
        set_flags(stack, self.log_flags);
        receiver
    }

    fn terrain_height(
        &mut self,
        _heap: &mut Heap,
        stack: &mut X87Stack,
        terrain: u32,
        method: u32,
        local: &mut SystemHeightLocal,
        site: u32,
    ) -> u32 {
        assert_eq!((terrain, method, site), (TERRAIN, METHOD, 0x216ac));
        self.events.push([site, site, terrain, 2]);
        self.observed = local.words;
        local.tail[2] = Some(self.output);
        set_flags(stack, self.query_flags);
        self.result
    }
}

fn run_case(initial: u32, log: u32, result: u32, output: u32) -> (X87Stack, Host) {
    let mut heap = Heap::default();
    heap.blocks.insert(SYSTEM, vec![0; 7]);
    heap.set_word(SYSTEM + 0x18, TERRAIN, 0);
    heap.blocks.insert(TERRAIN, vec![TABLE]);
    let mut table = vec![0; 9];
    table[8] = METHOD;
    heap.blocks.insert(TABLE, table);
    heap.blocks.insert(IMAGE + 0x394fc, vec![0]);
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3fc0_0000);
    stack.status |= initial as u16;
    let mut host = Host {
        log_flags: log,
        query_flags: (initial + 3 * log) & 63,
        result,
        output,
        observed: [0; 16],
        events: Vec::new(),
    };
    system_height_21490(
        &mut heap,
        &mut stack,
        SYSTEM,
        [0x8000_0000 | initial, 0x3f80_0000 | log],
        IMAGE,
        &mut host,
    );
    (stack, host)
}

#[test]
fn terrain_result_is_loaded_on_the_existing_stack() {
    let (stack, host) = run_case(0, 0, 1, 0x8000_0000);
    assert_eq!(host.events.len(), 1);
    assert_eq!(
        host.observed,
        [
            0x8000_0000,
            0x3f80_0000,
            0x4cbe_bc20,
            10,
            0,
            0,
            0,
            0,
            0x400,
            0,
            0,
            0,
            0xffff_fffe,
            u32::MAX,
            u32::MAX,
            u32::MAX,
        ]
    );
    assert_eq!(stack.st[0], crate::fld32(-0.0));
    assert_eq!(stack.st[1], crate::fld32(1.5));
    let (stack, _) = run_case(0, 0, 0, 0x3f80_0000);
    assert_eq!(stack.st[0], crate::fld32(0.0));
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 System height oracle"]
fn flags_and_virtual_calls_match_original() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let oracle = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_HEIGHT_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-height.exe")
        });
    let native = Command::new(oracle)
        .arg(root.join("ArealMap.dll"))
        .current_dir(&root)
        .output()
        .expect("launch native System height oracle");
    assert!(
        native.status.success(),
        "native oracle: {} {}",
        native.status,
        String::from_utf8_lossy(&native.stderr)
    );
    let mut expected = Vec::new();
    let values = [
        0x3f80_0000,
        0x8000_0000,
        0x7fc0_0000,
        0x7f80_0001,
        1,
        0xff80_0000,
    ];
    let mut offset = 0;
    for initial in 0..64 {
        for log in 0..64 {
            for result in 0..2 {
                let (stack, host) =
                    run_case(initial, log, result, values[((initial + log) % 6) as usize]);
                append_word(&mut expected, stack.status.into());
                append_word(&mut expected, stack.tags.into());
                for &byte in stack.st.iter().flatten() {
                    expected.push(byte);
                }
                for value in host.observed {
                    append_word(&mut expected, value);
                }
                append_word(&mut expected, host.events.len() as u32);
                for event in host.events {
                    for value in event {
                        append_word(&mut expected, value);
                    }
                }
                let end = expected.len();
                if native.stdout.get(offset..end) != Some(&expected[offset..end]) {
                    let actual = native.stdout.get(offset..end).unwrap_or(&[]);
                    let diff = actual
                        .iter()
                        .zip(&expected[offset..end])
                        .position(|(a, b)| a != b);
                    panic!("initial={initial:#x} log={log:#x} result={result} byte={diff:?} native={:02x?} rust={:02x?}",
                        diff.and_then(|i| actual.get(i..(i+16).min(actual.len()))),
                        diff.and_then(|i| expected.get(offset+i..(offset+i+16).min(end))));
                }
                offset = end;
            }
        }
    }
    assert_eq!(offset, native.stdout.len());
}
