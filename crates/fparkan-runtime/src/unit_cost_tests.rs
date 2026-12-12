use std::cell::Cell;

use fparkan_prototype::{unit_component_tree, UnitComponentRecord, UnitComponentTreeNode};

use crate::production::ResearchTable;

#[path = "../../../tools/oracle/compare.rs"]
mod oracle;

type ComponentCost = fn(
    &[UnitComponentRecord],
    &[UnitComponentTreeNode],
    usize,
    Option<&ResearchTable<'_>>,
    &mut f32,
    &mut f32,
) -> bool;

const IMPLEMENTATIONS: &[(&str, u32, ComponentCost)] = &[
    // SHA-256 d1dc4ea8535e2069b0a05c9e8be2724dd438ba44cca7a83007d8b2e50f9e35fa
    ("iron3d.dll", 0x56f50, crate::iron3d::component_cost),
    // SHA-256 ddfbdbde07832358fe6e35e01c8dba9b58e7313789498b6049ed51d4ed9baf99
    ("Behavior.dll", 0x29810, crate::behavior::component_cost),
    // SHA-256 17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e
    ("World3D.dll", 0x153a0, crate::world3d::component_cost),
];

#[derive(Clone, Copy, PartialEq)]
#[repr(u32)]
enum Lookup {
    Missing = 0,
    Unreadable = 1,
    Found = 2,
}

#[derive(Clone, Copy)]
struct Node {
    children: u32,
    kind: u32,
    lookup: Lookup,
    learned: u32,
    enabled: u32,
    ore: f32,
    power: f32,
}

const fn node(children: u32, ore: f32, power: f32) -> Node {
    Node {
        children,
        kind: 1,
        lookup: Lookup::Found,
        learned: 1,
        enabled: 1,
        ore,
        power,
    }
}

struct Vector {
    name: &'static str,
    table: bool,
    initial: [f32; 2],
    nodes: &'static [Node],
    success: bool,
    total: [f32; 2],
    // Per preorder node: 1-based find and read call numbers. Zero means no call.
    calls: &'static [[u16; 2]],
}

const VECTORS: &[Vector] = &[
    Vector {
        name: "the signaling NaN in the memory operand stays signaling until FADD",
        table: true,
        initial: [f32::from_bits(0x7fc0_0001), f32::from_bits(0x7f81_0000)],
        nodes: &[node(
            0,
            f32::from_bits(0x7f81_0000),
            f32::from_bits(0x7fc0_0001),
        )],
        success: true,
        total: [f32::from_bits(0x7fc1_0000), f32::from_bits(0x7fc0_0001)],
        calls: &[[1, 2]],
    },
    Vector {
        name: "FLD quiets the component price first",
        table: true,
        initial: [f32::from_bits(0x7f80_0001), f32::from_bits(0x7f90_0002)],
        nodes: &[node(
            0,
            f32::from_bits(0x7fc0_0000),
            f32::from_bits(0x7f80_0001),
        )],
        success: true,
        total: [f32::from_bits(0x7fc0_0000), f32::from_bits(0x7fc0_0001)],
        calls: &[[1, 2]],
    },
    Vector {
        name: "opposite infinities",
        table: true,
        initial: [f32::from_bits(0x7fcf_ffff), f32::INFINITY],
        nodes: &[node(0, f32::from_bits(0x7f80_0002), f32::NEG_INFINITY)],
        success: true,
        total: [f32::from_bits(0x7fcf_ffff), f32::from_bits(0xffc0_0000)],
        calls: &[[1, 2]],
    },
    Vector {
        name: "signed zero",
        table: true,
        initial: [-0.0, -0.0],
        nodes: &[node(0, -0.0, 0.0)],
        success: true,
        total: [-0.0, 0.0],
        calls: &[[1, 2]],
    },
    Vector {
        name: "absent table",
        table: false,
        initial: [0.0, 0.0],
        nodes: &[node(0, 7.0, 11.0)],
        success: false,
        total: [0.0, 0.0],
        calls: &[[0, 0]],
    },
    Vector {
        name: "inactive root skips subtree",
        table: true,
        initial: [1.0, 2.0],
        nodes: &[
            Node {
                kind: 0,
                ..node(1, 8.0, 16.0)
            },
            node(0, 7.0, 11.0),
        ],
        success: true,
        total: [1.0, 2.0],
        calls: &[[0, 0], [0, 0]],
    },
    Vector {
        name: "lookup failure",
        table: true,
        initial: [0.0, 0.0],
        nodes: &[Node {
            lookup: Lookup::Missing,
            ..node(0, 7.0, 11.0)
        }],
        success: false,
        total: [0.0, 0.0],
        calls: &[[1, 0]],
    },
    Vector {
        name: "read failure",
        table: true,
        initial: [0.0, 0.0],
        nodes: &[Node {
            lookup: Lookup::Unreadable,
            ..node(0, 7.0, 11.0)
        }],
        success: false,
        total: [0.0, 0.0],
        calls: &[[1, 2]],
    },
    Vector {
        name: "unlearned component contributes its cost",
        table: true,
        initial: [0.0, 0.0],
        nodes: &[Node {
            learned: 0,
            ..node(0, 7.0, 11.0)
        }],
        success: false,
        total: [7.0, 11.0],
        calls: &[[1, 2]],
    },
    Vector {
        name: "disabled component contributes its cost",
        table: true,
        initial: [3.0, 9.0],
        nodes: &[Node {
            enabled: 0,
            ..node(0, 7.0, 11.0)
        }],
        success: false,
        total: [10.0, 20.0],
        calls: &[[1, 2]],
    },
    Vector {
        name: "component adds to existing totals",
        table: true,
        initial: [3.0, 9.0],
        nodes: &[node(0, 7.0, 11.0)],
        success: true,
        total: [10.0, 20.0],
        calls: &[[1, 2]],
    },
    Vector {
        name: "depth-first traversal continues after an unlearned child",
        table: true,
        initial: [0.0, 0.0],
        nodes: &[
            node(2, 1.0, 10.0),
            Node {
                learned: 0,
                ..node(1, 2.0, 20.0)
            },
            node(0, 4.0, 40.0),
            node(0, 8.0, 80.0),
        ],
        success: false,
        total: [15.0, 150.0],
        calls: &[[1, 2], [3, 4], [5, 6], [7, 8]],
    },
    Vector {
        name: "missing root continues to children and inactive child skips subtree",
        table: true,
        initial: [0.0, 0.0],
        nodes: &[
            Node {
                lookup: Lookup::Missing,
                learned: 0,
                enabled: 0,
                ..node(2, 1.0, 10.0)
            },
            Node {
                kind: 0,
                ..node(1, 2.0, 20.0)
            },
            node(0, 4.0, 40.0),
            node(0, 8.0, 80.0),
        ],
        success: false,
        total: [8.0, 80.0],
        calls: &[[1, 0], [0, 0], [0, 0], [2, 3]],
    },
    Vector {
        name: "each ore addition rounds to f32",
        table: true,
        initial: [0.0, 0.0],
        nodes: &[
            node(2, 16_777_216.0, 1.0),
            node(0, 1.0, 2.0),
            node(0, 1.0, 2.0),
        ],
        success: true,
        total: [16_777_216.0, 5.0],
        calls: &[[1, 2], [3, 4], [5, 6]],
    },
    Vector {
        name: "nonzero kind and flags with signed fractional costs",
        table: true,
        initial: [-1.0, 1.0],
        nodes: &[
            Node {
                kind: u32::MAX,
                learned: 2,
                enabled: u32::MAX,
                ..node(1, -2.0, 0.5)
            },
            node(0, 0.125, -1.5),
        ],
        success: true,
        total: [-2.875, 0.0],
        calls: &[[1, 2], [3, 4]],
    },
    Vector {
        name: "unreadable root continues to child",
        table: true,
        initial: [0.0, 0.0],
        nodes: &[
            Node {
                lookup: Lookup::Unreadable,
                ..node(1, 1.0, 10.0)
            },
            node(0, 3.0, 4.0),
        ],
        success: false,
        total: [3.0, 4.0],
        calls: &[[1, 2], [3, 4]],
    },
    Vector {
        name: "all siblings succeed",
        table: true,
        initial: [0.0, 0.0],
        nodes: &[node(2, 1.0, 10.0), node(0, 2.0, 20.0), node(0, 4.0, 40.0)],
        success: true,
        total: [7.0, 70.0],
        calls: &[[1, 2], [3, 4], [5, 6]],
    },
    Vector {
        name: "overflow and subnormal sums",
        table: true,
        initial: [f32::MAX, f32::from_bits(1)],
        nodes: &[node(0, f32::MAX, f32::from_bits(1))],
        success: true,
        total: [f32::INFINITY, f32::from_bits(2)],
        calls: &[[1, 2]],
    },
    Vector {
        name: "disabled root continues to child",
        table: true,
        initial: [0.0, 0.0],
        nodes: &[
            Node {
                enabled: 0,
                ..node(1, 1.0, 10.0)
            },
            node(0, 3.0, 4.0),
        ],
        success: false,
        total: [4.0, 14.0],
        calls: &[[1, 2], [3, 4]],
    },
    Vector {
        name: "missing and unreadable siblings are both visited",
        table: true,
        initial: [0.0, 0.0],
        nodes: &[
            node(2, 3.0, 4.0),
            Node {
                lookup: Lookup::Missing,
                ..node(0, 2.0, 20.0)
            },
            Node {
                lookup: Lookup::Unreadable,
                ..node(0, 4.0, 40.0)
            },
        ],
        success: false,
        total: [3.0, 4.0],
        calls: &[[1, 2], [3, 0], [4, 5]],
    },
];

const HEADER_WORDS: usize = 3;
const NODE_WORDS: usize = 8;
const ORDER_WORD: usize = 7;

fn input_packet(vector: &Vector) -> Vec<u8> {
    let [ore, power] = vector.initial.map(f32::to_bits);
    [u32::from(vector.table), ore, power]
        .into_iter()
        .chain(vector.nodes.iter().flat_map(|row| {
            [
                row.children,
                row.kind,
                row.lookup as u32,
                row.learned,
                row.enabled,
                row.ore.to_bits(),
                row.power.to_bits(),
                0,
            ]
        }))
        .flat_map(u32::to_le_bytes)
        .collect()
}

fn run_cost(packet: &mut [u8], cost: ComponentCost) -> u32 {
    let words: Vec<u32> = packet
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect();
    let rows: Vec<[u32; NODE_WORDS]> = words[HEADER_WORDS..]
        .chunks_exact(NODE_WORDS)
        .map(|row| row.try_into().unwrap())
        .collect();
    let records: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(index, &[children, kind, ..])| {
            let mut resource_raw = [0; 32];
            resource_raw[0] = u8::try_from(index + 1).unwrap();
            UnitComponentRecord {
                archive_raw: [0; 32],
                resource_raw,
                kind,
                parent_or_link: 0,
                description_raw: [0; 32],
                tail0: 0,
                immediate_child_count: children,
            }
        })
        .collect();
    let tree = unit_component_tree(&records).expect("valid preorder fixture");
    let orders = vec![Cell::new(0_u32); rows.len()];
    let calls = Cell::new(0_u32);
    let next_call = || {
        let next = calls.get() + 1;
        calls.set(next);
        next
    };
    let find = |key: &[u8; 32]| {
        let index = usize::from(key[0]) - 1;
        assert_eq!(*key, records[index].resource_raw);
        assert_eq!(orders[index].replace(next_call()), 0, "repeated find");
        if rows[index][2] == Lookup::Missing as u32 {
            -1
        } else {
            i32::try_from(index).unwrap()
        }
    };
    let read = |index: i32| {
        let index = usize::try_from(index).unwrap();
        let order = orders[index].get();
        assert_ne!(order, 0, "read before find");
        assert_eq!(order, calls.get(), "read did not follow its find");
        orders[index].set(order | (next_call() << 16));
        let [_, _, mode, learned, enabled, ore, power, _] = rows[index];
        (mode != Lookup::Unreadable as u32).then_some([learned, 0, enabled, 0, 0, power, ore, 0])
    };
    let table = ResearchTable {
        find: &find,
        read: &read,
    };
    let mut ore = f32::from_bits(words[1]);
    let mut power = f32::from_bits(words[2]);
    let success = cost(
        &records,
        &tree,
        0,
        (words[0] != 0).then_some(&table),
        &mut ore,
        &mut power,
    );

    packet[4..8].copy_from_slice(&ore.to_bits().to_le_bytes());
    packet[8..12].copy_from_slice(&power.to_bits().to_le_bytes());
    for (row, order) in packet[HEADER_WORDS * 4..]
        .chunks_exact_mut(NODE_WORDS * 4)
        .zip(orders)
    {
        row[ORDER_WORD * 4..].copy_from_slice(&order.get().to_le_bytes());
    }
    u32::from(success)
}

#[test]
fn unit_cost_matches_recorded_vectors() {
    for &(module, _, cost) in IMPLEMENTATIONS {
        for vector in VECTORS {
            let context = format!("{module}, {}", vector.name);
            let mut actual = input_packet(vector);
            let result = run_cost(&mut actual, cost);
            assert_eq!(result, u32::from(vector.success), "{context}, return value");
            let totals = [
                u32::from_le_bytes(actual[4..8].try_into().unwrap()),
                u32::from_le_bytes(actual[8..12].try_into().unwrap()),
            ];
            assert_eq!(totals, vector.total.map(f32::to_bits), "{context}, totals");
            assert_eq!(vector.nodes.len(), vector.calls.len(), "{context}");
            for (index, (row, &expected)) in actual[HEADER_WORDS * 4..]
                .chunks_exact(NODE_WORDS * 4)
                .zip(vector.calls)
                .enumerate()
            {
                let order = &row[ORDER_WORD * 4..];
                let calls = [
                    u16::from_le_bytes(order[..2].try_into().unwrap()),
                    u16::from_le_bytes(order[2..].try_into().unwrap()),
                ];
                assert_eq!(calls, expected, "{context}, call order at node {index}");
            }
        }
    }
}

#[test]
#[ignore = "requires the original 32-bit GOG DLLs"]
fn unit_cost_matches_original_dlls() {
    let inputs: Vec<_> = VECTORS.iter().map(input_packet).collect();
    for &(module, rva, cost) in IMPLEMENTATIONS {
        oracle::compare_abi(module, rva, 0, "unitcost", &inputs, |packet| {
            run_cost(packet, cost)
        });
    }
}
