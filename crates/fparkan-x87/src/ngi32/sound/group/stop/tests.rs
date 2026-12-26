use super::*;

const GROUP: u32 = 0x3d600400;
const ROWS: u32 = 0x3d601000;
const ALTERNATE: u32 = 0x3d602000;
const FIRST: u32 = 0x3d606100;
const LAST: u32 = 0x3d606120;
const INITIAL_HRESULT: u32 = 0x3a3b3c3d;
const FAILURE: u32 = 0x80004005;

fn run(handle: u32, rebind: bool) -> Vec<u32> {
    let mut heap = Heap::default();
    heap.blocks.insert(GROUP, vec![0; 8]);
    heap.blocks.insert(ROWS, vec![0xa5a5a5a5; 3 * 34]);
    heap.blocks.insert(ALTERNATE, vec![0; 3 * 34]);
    for (offset, pointer) in [(0, FIRST), (0x88, 0), (0x110, LAST)] {
        heap.set_word(ROWS + offset, pointer, 0);
    }
    heap.set_word(GROUP + 0xc, 3, 0);
    heap.set_word(GROUP + 0x14, ROWS, 0);
    let mut expected = heap.clone();
    let mut sound = Sound::default();
    let mut globals = Globals {
        hresult: INITIAL_HRESULT,
        driver_ptr: 0,
        draw: 0,
        device: 0,
        window: 0,
    };
    let mut trace = Vec::new();
    let result = stop_group_def0(
        &mut trace,
        &mut heap,
        &mut sound,
        &mut globals,
        GROUP,
        handle,
        |trace, heap, _, globals, buffer| {
            trace.push((buffer, globals.hresult));
            if rebind && buffer == FIRST {
                heap.set_word(GROUP + 0xc, 1, 0);
                heap.set_word(GROUP + 0x14, ALTERNATE, 0);
            }
            match buffer {
                FIRST => FAILURE,
                LAST => 1,
                _ => panic!("unexpected buffer"),
            }
        },
    );
    if rebind {
        expected.set_word(GROUP + 0xc, 1, 0);
        expected.set_word(GROUP + 0x14, ALTERNATE, 0);
    }
    for index in [0, 2] {
        if handle == u32::MAX || handle == index {
            let row = ROWS + 0x88 * index;
            expected.set_byte(row + 0x81, 0, 0);
            expected.set_byte(row + 0x82, 0, 0);
            expected.set_word(row + 0x6c, 0, 0);
        }
    }
    let (expected_result, expected_hr, expected_trace) = match handle {
        0 => (FAILURE, FAILURE, vec![(FIRST, INITIAL_HRESULT)]),
        1 => (0, INITIAL_HRESULT, vec![]),
        2 => (1, 1, vec![(LAST, INITIAL_HRESULT)]),
        u32::MAX => (1, 1, vec![(FIRST, INITIAL_HRESULT), (LAST, FAILURE)]),
        _ => unreachable!(),
    };
    assert_eq!(heap, expected, "stop handle {handle:#x}");
    assert_eq!(trace, expected_trace, "stop handle {handle:#x}");
    assert_eq!((result, globals.hresult), (expected_result, expected_hr));
    assert_eq!(sound, Sound::default());
    let mut snapshot = vec![
        handle,
        u32::from(rebind),
        result,
        globals.hresult,
        trace.len() as u32,
    ];
    for address in [GROUP, ROWS, ALTERNATE] {
        snapshot.extend_from_slice(&heap.blocks[&address]);
    }
    snapshot.extend(trace.iter().map(|&(buffer, _)| match buffer {
        FIRST => 0,
        LAST => 2,
        _ => unreachable!(),
    }));
    snapshot.extend(trace.iter().map(|&(_, hr)| hr));
    snapshot
}

#[test]
fn stop_group_matches_vectors() {
    for (handle, rebind) in [(0, false), (1, false), (2, false), (u32::MAX, true)] {
        run(handle, rebind);
    }
}

#[test]
fn empty_stop_skips_storage_and_preserves_eax() {
    let mut heap = Heap::default();
    heap.blocks.insert(GROUP, vec![0; 8]);
    let mut sound = Sound::default();
    let mut globals = Globals {
        hresult: INITIAL_HRESULT,
        driver_ptr: 0,
        draw: 0,
        device: 0,
        window: 0,
    };
    for (count, handle, expected) in [
        (0, u32::MAX, 0),
        (u32::MAX, u32::MAX, u32::MAX),
        (0, 0x7fffffff, 0x80000000),
    ] {
        heap.set_word(GROUP + 0xc, count, 0);
        let initial = heap.clone();
        let result = stop_group_def0(
            &mut (),
            &mut heap,
            &mut sound,
            &mut globals,
            GROUP,
            handle,
            |_, _, _, _, _| panic!("unexpected Stop"),
        );
        assert_eq!(result, expected);
        assert_eq!(heap, initial);
        assert_eq!(globals.hresult, INITIAL_HRESULT);
    }
}

#[test]
#[ignore = "requires GOG and the 32-bit ngi_sound_stop oracle"]
fn stop_group_matches_original_full() {
    let root = std::path::PathBuf::from(
        std::env::var_os("FPARKAN_GOG_ROOT")
            .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into()),
    );
    let oracle = std::env::var_os("FPARKAN_NGI_SOUND_STOP_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/ngi_sound_stop.exe")
        });
    let output = std::process::Command::new(oracle)
        .arg(root.join("AniMesh.dll"))
        .output()
        .expect("launch stop oracle");
    assert!(
        output.status.success(),
        "stop oracle: {:?} {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let data = String::from_utf8(output.stdout).expect("stop oracle output");
    let lines: Vec<_> = data.lines().collect();
    assert_eq!(lines.len(), 4);
    for ((handle, rebind), line) in [(0, false), (1, false), (2, false), (u32::MAX, true)]
        .into_iter()
        .zip(lines)
    {
        let mut fields = line.split_whitespace();
        assert_eq!(fields.next(), Some("S"));
        let native: Vec<_> = fields
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        assert_eq!(
            run(handle, rebind),
            native,
            "stop native handle {handle:#x}"
        );
    }
}
