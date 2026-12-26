use super::{matrix_at_offset_5320, node_matrix_5320, NodeMatrixTable, PoseMatrixNode};

struct Case {
    name: &'static str,
    node: u32,
    mode: u32,
    rebind: bool,
    // Native EAX, output pointer, post-refresh base/count, packed dirty, child queries.
    native: [u32; 6],
}

const CASES: [Case; 8] = [
    Case {
        name: "identity_skips_refresh",
        node: 1,
        mode: 1,
        rebind: true,
        native: [2, 0x10025d88, 0x4000, 2, 0x13570009, 0],
    },
    Case {
        name: "local_clean",
        node: 1,
        mode: 0,
        rebind: false,
        native: [2, 0x4190, 0x4000, 2, 0x13570000, 0],
    },
    Case {
        name: "world_clean",
        node: 1,
        mode: 2,
        rebind: false,
        native: [2, 0x4150, 0x4000, 2, 0x13570000, 0],
    },
    Case {
        name: "local_rebind",
        node: 1,
        mode: 0,
        rebind: true,
        native: [0xaabb0010, 0x6190, 0x6000, 0xaabb0010, 0x13570000, 2],
    },
    Case {
        name: "world_rebind",
        node: 1,
        mode: 2,
        rebind: true,
        native: [0xaabb0010, 0x6150, 0x6000, 0xaabb0010, 0x13570000, 2],
    },
    Case {
        name: "other_rebind",
        node: 1,
        mode: 3,
        rebind: true,
        native: [0xaabb0010, 0xfedcba98, 0x6000, 0xaabb0010, 0x13570000, 2],
    },
    Case {
        name: "empty_order_keeps_dirty",
        node: 0,
        mode: 0,
        rebind: false,
        native: [2, 0x4060, 0x4000, 2, 0x13570009, 0],
    },
    Case {
        name: "wrapped_index",
        node: u32::MAX,
        mode: 2,
        rebind: false,
        native: [2, 0x3ef0, 0x4000, 2, 0x13570000, 0],
    },
];

fn query(c: &Case) -> [u32; 4] {
    let mut table = NodeMatrixTable {
        base: 0x4000,
        count: 2,
    };
    let mut address = 0xfedcba98;
    let mut refreshes = 0;
    let eax = node_matrix_5320(&mut table, c.node, c.mode, &mut address, |live_table| {
        refreshes += 1;
        if c.rebind {
            // The native fixture makes this change during the final +0xae10
            // callback. This test checks the caller's use of the updated table.
            live_table.base = 0x6000;
            live_table.count = 0xaabb0010;
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(refreshes, u32::from(c.mode != 1), "{}", c.name);
    [eax, address, table.base, table.count]
}

#[test]
fn node_matrix_matches_native_vectors() {
    for case in &CASES {
        assert_eq!(query(case), case.native[..4], "{}", case.name);
    }
}

#[test]
fn shared_matrix_is_initialized_and_other_addresses_are_read_late() {
    let identity = matrix_at_offset_5320(&[], query(&CASES[0])[1]).unwrap();
    assert_eq!(
        *identity,
        std::array::from_fn(|i| if i % 5 == 0 { 1f32.to_bits() } else { 0 })
    );
    let blank = PoseMatrixNode {
        component: 0,
        authored_node: 0,
        sampled_phases: [0; 2],
        local: [1; 16],
        model: [2; 16],
        world: [3; 16],
        world_quaternions: [[0; 4]; 2],
    };
    let mut nodes = [blank.clone(), blank];
    let model = query(&CASES[1])[1] - 0x4000;
    let world = query(&CASES[2])[1] - 0x4000;
    nodes[1].model[7] = 0xabcd_effe;
    nodes[1].world[7] = 0x8000_0000;
    assert_eq!(matrix_at_offset_5320(&nodes, model), Some(&nodes[1].model));
    assert_eq!(matrix_at_offset_5320(&nodes, world), Some(&nodes[1].world));
    assert_eq!(matrix_at_offset_5320(&nodes, model + 1), None);
    assert_eq!(matrix_at_offset_5320(&nodes, world + 0x130), None);
}

#[test]
#[ignore = "set FPARKAN_ANIMESH_NODE_MATRIX_ORACLE to animesh_node_matrix.cpp output"]
fn node_matrix_matches_native_replay() {
    let path = std::env::var_os("FPARKAN_ANIMESH_NODE_MATRIX_ORACLE").unwrap();
    let capture = std::fs::read_to_string(path).unwrap();
    let mut output = capture.lines();
    let identity = matrix_at_offset_5320(&[], query(&CASES[0])[1]).unwrap();
    let words = identity.map(|word| format!("{word:08x}")).join(" ");
    assert_eq!(output.next().unwrap(), format!("identity {words}"));
    let lines: Vec<_> = output.collect();
    assert_eq!(lines.len(), CASES.len());
    for (case, line) in CASES.iter().zip(lines) {
        let [eax, out, base, count] = query(case);
        let [_, _, _, _, dirty, calls] = case.native;
        assert_eq!(
            line,
            format!("{} eax={eax:08x} out={out:08x} base={base:08x} count={count:08x} dirty={dirty:08x} calls={calls} sw=0000 tw=00", case.name),
            "{}",
            case.name,
        );
    }
}
