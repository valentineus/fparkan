use super::*;

const PROVIDER: u32 = 0x3400_0000;
const MESH: u32 = 0x3401_0000;
const TABLE: u32 = 0x3402_0000;
const OUTPUT: u32 = 0x3403_0000;
const METHOD: u32 = 0x1234_5678;
const MODES: [u32; 6] = [0, 1, 2, 3, 0x8000_0000, u32::MAX];
const IMAGE: u32 = 0x2000_0000;
const SP: u32 = 0x3404_0080;

fn frame_fixture() -> Heap {
    let mut heap = Heap::default();
    for (address, words) in [(PROVIDER, 8), (MESH, 1), (TABLE, 10), (SP - 0x40, 0x60 / 4)] {
        heap.blocks.insert(address, vec![0xcccc_cccc; words]);
    }
    for (address, value) in [
        (PROVIDER + 0x1c, MESH),
        (MESH, TABLE),
        (TABLE + 0x24, METHOD),
        (SP, 0x1122_3344),
        (SP + 4, PROVIDER),
        (SP + 8, 2),
        (SP + 12, OUTPUT),
    ] {
        heap.set_word(address, value, 0);
    }
    heap
}

fn mesh_return(heap: &Heap, call: BuildingSphereCall) -> BuildingSphereRegisters {
    BuildingSphereRegisters {
        eax: 0x8000_0001,
        ecx: 0x1234,
        edx: 0x5678,
        esp: call.esp + 16,
        eip: heap.word(call.esp, 0),
    }
}

#[test]
fn nested_frame_preserves_pushes_registers_and_both_returns() {
    let mut heap = frame_fixture();
    let result = sphere_330a0_in_frame(&mut heap, IMAGE, SP, |heap, call| {
        assert_eq!(
            call,
            BuildingSphereCall {
                receiver: MESH,
                table: TABLE,
                method: METHOD,
                eax: MESH,
                ecx: TABLE,
                edx: 2,
                esp: SP - 16,
            }
        );
        assert_eq!(
            (0..4)
                .map(|i| heap.word(call.esp + 4 * i, 0))
                .collect::<Vec<_>>(),
            [IMAGE + 0x330b7, MESH, 2, OUTPUT]
        );
        heap.set_word(SP, 0x5566_7788, 0);
        Ok::<_, ()>(mesh_return(heap, call))
    })
    .unwrap();
    assert_eq!(
        result,
        BuildingSphereOutcome::Returned(BuildingSphereRegisters {
            eax: 0x8000_0001,
            ecx: 0x1234,
            edx: 0x5678,
            esp: SP + 16,
            eip: 0x5566_7788,
        })
    );
    assert_eq!(heap.word(SP - 16, 0), IMAGE + 0x330b7);
}

#[test]
fn pushes_precede_aliased_provider_and_table_reads() {
    let mut heap = frame_fixture();
    heap.set_word(SP + 4, SP - 0x20, 0);
    heap.set_word(SP - 4, 0xdead_beef, 0);
    heap.set_word(SP + 12, MESH, 0);
    let result = sphere_330a0_in_frame(&mut heap, IMAGE, SP, |heap, call| {
        assert_eq!((call.receiver, call.method), (MESH, METHOD));
        Ok::<_, ()>(mesh_return(heap, call))
    })
    .unwrap();
    assert!(matches!(result, BuildingSphereOutcome::Returned(_)));

    let mut heap = frame_fixture();
    heap.set_word(PROVIDER + 0x1c, SP - 8, 0);
    heap.set_word(SP + 8, TABLE, 0);
    heap.set_word(SP - 8, 0xdead_beef, 0);
    let result = sphere_330a0_in_frame(&mut heap, IMAGE, SP, |heap, call| {
        assert_eq!(
            (call.receiver, call.table, call.method),
            (SP - 8, TABLE, METHOD)
        );
        Ok::<_, ()>(mesh_return(heap, call))
    })
    .unwrap();
    assert!(matches!(result, BuildingSphereOutcome::Returned(_)));

    let mut heap = frame_fixture();
    heap.set_word(MESH, SP - 0x34, 0);
    heap.set_word(SP - 16, METHOD, 0);
    let result = sphere_330a0_in_frame(&mut heap, IMAGE, SP, |heap, call| {
        assert_eq!(call.method, METHOD);
        assert_eq!(heap.word(SP - 16, 0), IMAGE + 0x330b7);
        Ok::<_, ()>(mesh_return(heap, call))
    })
    .unwrap();
    assert!(matches!(result, BuildingSphereOutcome::Returned(_)));
}

#[test]
fn changed_mesh_return_skips_the_building_ret() {
    let mut heap = frame_fixture();
    heap.set_word(SP + 12, SP - 16, 0);
    let result = sphere_330a0_in_frame(&mut heap, IMAGE, SP, |heap, call| {
        let output = heap.word(call.esp + 12, 0);
        assert_eq!(output, call.esp);
        heap.set_word(output, 0xface_0000, 0);
        Ok::<_, ()>(mesh_return(heap, call))
    })
    .unwrap();
    assert_eq!(
        result,
        BuildingSphereOutcome::Transferred(BuildingSphereRegisters {
            eax: 0x8000_0001,
            ecx: 0x1234,
            edx: 0x5678,
            esp: SP,
            eip: 0xface_0000,
        })
    );
}

#[test]
fn faults_preserve_prior_pushes_and_final_ret_is_checked() {
    let mut heap = frame_fixture();
    heap.set_word(PROVIDER + 0x1c, 0, 0);
    let result = sphere_330a0_in_frame(&mut heap, IMAGE, SP, |_, _| -> Result<_, ()> {
        panic!("unexpected call")
    });
    assert_eq!(
        result,
        Err(BuildingSphereError::Access {
            site: 0x330b2,
            address: 0
        })
    );
    assert_eq!(heap.word(SP - 4, 0), OUTPUT);
    assert_eq!(heap.word(SP - 8, 0), 2);
    assert_eq!(heap.word(SP - 12, 0), 0);
    assert_eq!(heap.word(SP - 16, 0), 0xcccc_cccc);

    let mut heap = frame_fixture();
    let result = sphere_330a0_in_frame(&mut heap, IMAGE, SP, |heap, call| {
        let result = mesh_return(heap, call);
        heap.blocks.remove(&(SP - 0x40));
        Ok::<_, ()>(result)
    });
    assert_eq!(
        result,
        Err(BuildingSphereError::Access {
            site: 0x330b7,
            address: SP
        })
    );
}

#[test]
fn missing_slot_and_mesh_error_leave_the_live_frame() {
    let mut heap = frame_fixture();
    heap.blocks.remove(&TABLE);
    let result = sphere_330a0_in_frame(&mut heap, IMAGE, SP, |_, _| -> Result<_, ()> {
        panic!("unexpected call")
    });
    assert_eq!(
        result,
        Err(BuildingSphereError::Access {
            site: 0x330b4,
            address: TABLE + 0x24,
        })
    );
    assert_eq!(heap.word(SP - 12, 0), MESH);
    assert_eq!(heap.word(SP - 16, 0), 0xcccc_cccc);

    let mut heap = frame_fixture();
    let result = sphere_330a0_in_frame(&mut heap, IMAGE, SP, |_, _| {
        Err::<BuildingSphereRegisters, _>(7)
    });
    assert_eq!(
        result,
        Err(BuildingSphereError::Call {
            site: 0x330b4,
            error: 7
        })
    );
    assert_eq!(heap.word(SP - 16, 0), IMAGE + 0x330b7);
}

fn run(mode: u32, alias: u32) -> [u32; 12] {
    let mut heap = Heap::default();
    for (address, words) in [(PROVIDER, 8), (MESH, 1), (TABLE, 10), (OUTPUT, 4)] {
        heap.blocks.insert(address, vec![0; words]);
    }
    heap.set_word(PROVIDER + 0x1c, MESH, 0);
    heap.set_word(MESH, TABLE, 0);
    heap.set_word(TABLE + 0x24, METHOD, 0);
    for i in 0..4 {
        heap.set_word(OUTPUT + 4 * i, 0x7654_3210 + i, 0);
    }
    let output = match alias {
        0 => 0,
        1 => OUTPUT + 4,
        2 => PROVIDER + 0x1c,
        3 => MESH,
        4 => TABLE + 0x24,
        _ => panic!("invalid output alias"),
    };
    let seed = 0x7182_a3b4 ^ mode ^ alias;
    let mut calls = 0;
    let eax = sphere_330a0(
        &mut heap,
        PROVIDER,
        mode,
        output,
        |heap, mesh, slot| {
            assert_eq!((mesh, slot), (MESH, TABLE + 0x24));
            Ok(heap.word(slot, 0x330b4))
        },
        |heap, mesh, method, m, out| {
            calls += 1;
            assert_eq!((mesh, method, m, out), (MESH, METHOD, mode, output));
            if out != 0 {
                heap.set_word(out, mode ^ seed, 0);
            }
            Ok::<_, ()>(0xf000_0000 ^ mode ^ seed)
        },
    )
    .unwrap();
    let mut result = [0; 12];
    result[..5].copy_from_slice(&[mode, alias, seed, eax, calls]);
    result[5..8].copy_from_slice(&[
        if heap.word(PROVIDER + 0x1c, 0) == MESH {
            1
        } else {
            heap.word(PROVIDER + 0x1c, 0)
        },
        if heap.word(MESH, 0) == TABLE {
            2
        } else {
            heap.word(MESH, 0)
        },
        heap.word(TABLE + 0x24, 0),
    ]);
    for i in 0..4 {
        result[8 + i] = heap.word(OUTPUT + i as u32 * 4, 0);
    }
    result
}

#[test]
fn forwards_modes_aliases_and_return() {
    for mode in MODES {
        for alias in 0..5 {
            let result = run(mode, alias);
            assert_eq!(result[4], 1);
            assert_eq!(result[3], 0xf000_0000 ^ mode ^ result[2]);
        }
    }
}

#[test]
#[ignore = "requires the GOG Terrain image and built terrain_building_sphere.exe"]
fn matches_native_forwarding() {
    let exe = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/terrain_building_sphere.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let output = std::process::Command::new(exe)
        .arg(root.join("AniMesh.dll"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.status);
    let mut rows = 0;
    for line in std::str::from_utf8(&output.stdout).unwrap().lines() {
        let words: Vec<_> = line
            .split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        assert_eq!(words.len(), 12);
        assert!(MODES.contains(&words[0]) && words[1] < 5);
        assert_eq!(run(words[0], words[1]).as_slice(), words, "{line}");
        rows += 1;
    }
    assert_eq!(rows, 30);
}
