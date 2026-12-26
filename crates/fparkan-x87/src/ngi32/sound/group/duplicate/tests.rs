use super::*;

const GROUP: u32 = 0x3d600400;
const ROWS: u32 = 0x3d601000;
const ALTERNATE: u32 = 0x3d602000;
const TARGET: u32 = 0x3d603000;
const DEVICE: u32 = 0x3d604000;
const ASSET: u32 = 0x0aaa8888;
const INITIAL_HRESULT: u32 = 0x3a3b3c3d;
const FAILURE: u32 = 0x80004005;

fn run(mode: u32) -> Vec<u32> {
    let mut heap = Heap::default();
    heap.blocks.insert(GROUP, vec![0; 8]);
    heap.blocks.insert(ROWS, vec![0; 3 * 34]);
    heap.blocks.insert(ALTERNATE, vec![0xc3c3c3c3; 3 * 34]);
    heap.blocks.insert(TARGET, vec![0xa5a5a5a5; 34]);
    heap.set_word(TARGET + 0x78, ASSET, 0);
    for i in 0..3 {
        heap.set_word(ROWS + 0x88 * i, 0x01020304 + i, 0);
        heap.set_word(ROWS + 0x88 * i + 0x78, ASSET, 0);
    }
    if mode == 1 {
        heap.set_word(ROWS, 0, 0);
        heap.set_byte(ROWS + 0x88 + 0x7f, 1, 0);
        heap.set_word(ROWS + 2 * 0x88 + 0x78, ASSET ^ 4, 0);
    }
    heap.set_word(
        GROUP + 0xc,
        match mode {
            0 => u32::MAX,
            1 => 3,
            _ => 1,
        },
        0,
    );
    heap.set_word(GROUP + 0x14, if mode == 0 { 0 } else { ROWS }, 0);
    heap.set_word(GROUP + 0x18, DEVICE, 0);
    let initial = heap.clone();
    let mut sound = Sound::default();
    let mut globals = Globals {
        hresult: INITIAL_HRESULT,
        driver_ptr: 0,
        draw: 0,
        device: 0,
        window: 0,
    };
    let mut trace = Vec::new();
    let result = duplicate_group_buffer_e900(
        &mut trace,
        &mut heap,
        &mut sound,
        &mut globals,
        GROUP,
        TARGET,
        |trace, heap, _, globals, receiver, buffer, out| {
            assert_eq!((receiver, out), (DEVICE, TARGET));
            let call = trace.len();
            trace.push((buffer, globals.hresult));
            if call == 0 {
                if mode == 2 || mode == 4 {
                    heap.set_word(GROUP + 0xc, 3, 0);
                }
                if mode == 4 {
                    heap.set_word(GROUP + 0x14, ALTERNATE, 0);
                }
                heap.set_byte(out + 0x7f, 0xff, 0);
                if mode != 2 && mode != 4 {
                    heap.set_word(out, 0x0ddd9999, 0);
                }
                FAILURE
            } else {
                assert_eq!(call, 1);
                for (offset, value) in [(0x60, 0xab12), (0x64, 0xab34), (0x68, 0xab56)] {
                    heap.set_word(ROWS + 0x88 + offset, value, 0);
                }
                heap.set_word(out, 0x0ddd8888, 0);
                1
            }
        },
    );

    // Independently check every byte, including untouched bytes and the alternate array.
    let mut expected = initial;
    let two_calls = mode == 2 || mode == 4;
    if mode >= 2 {
        expected.set_byte(TARGET + 0x7f, 0, 0);
    }
    if mode == 3 {
        expected.set_word(TARGET, 0x0ddd9999, 0);
    }
    if two_calls {
        expected.set_word(GROUP + 0xc, 3, 0);
        if mode == 4 {
            expected.set_word(GROUP + 0x14, ALTERNATE, 0);
        }
        expected.set_word(TARGET, 0x0ddd8888, 0);
        expected.set_byte(TARGET + 0x7f, 1, 0);
        for (offset, value) in [(0x60, 0xab12), (0x64, 0xab34), (0x68, 0xab56)] {
            expected.set_word(ROWS + 0x88 + offset, value, 0);
            expected.set_word(TARGET + offset, value, 0);
        }
    }
    let expected_trace = match mode {
        0 | 1 => vec![],
        3 => vec![(0x01020304, INITIAL_HRESULT)],
        _ => vec![(0x01020304, INITIAL_HRESULT), (0x01020305, FAILURE)],
    };
    let expected_hr = match mode {
        0 | 1 => INITIAL_HRESULT,
        3 => FAILURE,
        _ => 1,
    };
    assert_eq!(heap, expected, "duplicate mode {mode}");
    assert_eq!(trace, expected_trace, "duplicate mode {mode}");
    assert_eq!((result, globals.hresult), (two_calls, expected_hr));
    assert_eq!(sound, Sound::default());

    let mut snapshot = vec![mode, u32::from(result), globals.hresult, trace.len() as u32];
    for address in [GROUP, TARGET, ROWS, ALTERNATE] {
        snapshot.extend_from_slice(&heap.blocks[&address]);
    }
    snapshot.extend(trace.iter().map(|&(buffer, _)| buffer));
    snapshot.extend(trace.iter().map(|&(_, hr)| hr));
    snapshot
}

#[test]
fn duplicate_group_buffer_matches_vectors() {
    for mode in 0..5 {
        run(mode);
    }
}

#[test]
#[ignore = "requires GOG and the 32-bit ngi_sound_duplicate oracle"]
fn duplicate_group_buffer_matches_original_full() {
    let root = std::path::PathBuf::from(
        std::env::var_os("FPARKAN_GOG_ROOT")
            .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into()),
    );
    let oracle = std::env::var_os("FPARKAN_NGI_SOUND_DUPLICATE_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/ngi_sound_duplicate.exe")
        });
    let output = std::process::Command::new(oracle)
        .arg(root.join("AniMesh.dll"))
        .output()
        .expect("launch duplicate oracle");
    assert!(
        output.status.success(),
        "duplicate oracle: {:?} {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let data = String::from_utf8(output.stdout).expect("duplicate oracle output");
    let lines: Vec<_> = data.lines().collect();
    assert_eq!(lines.len(), 5);
    for (mode, line) in lines.iter().enumerate() {
        let mut fields = line.split_whitespace();
        assert_eq!(fields.next(), Some("D"));
        let native: Vec<_> = fields
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        assert_eq!(run(mode as u32), native, "duplicate native mode {mode}");
    }
}
