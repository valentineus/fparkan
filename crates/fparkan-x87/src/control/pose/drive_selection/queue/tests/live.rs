use super::*;
use crate::control::pose::{
    drive_selection::drive_state_matches_1000,
    supports::{SupportMember, SupportReference},
};
use std::collections::BTreeMap;

type Group = BTreeMap<String, Vec<Vec<u32>>>;

fn fields(line: &str) -> (&str, Vec<u32>) {
    let mut fields = line.split('\t');
    let name = fields.next().unwrap();
    let words = fields
        .map(|v| u32::from_str_radix(v, 16).unwrap())
        .collect();
    (name, words)
}

fn only<'a>(group: &'a Group, name: &str, size: usize) -> &'a [u32] {
    let rows = group.get(name).unwrap_or_else(|| panic!("missing {name}"));
    assert_eq!(rows.len(), 1, "{name} row count");
    assert_eq!(rows[0].len(), size, "{name} width");
    &rows[0]
}

fn groups(trace: &str) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for line in trace.lines().filter(|line| line.starts_with("ROUTE_")) {
        let (name, words) = fields(line);
        if name == "ROUTE_IN" {
            groups.push(Group::new());
        }
        groups
            .last_mut()
            .expect("route entry")
            .entry(name.to_owned())
            .or_default()
            .push(words);
    }
    groups
}

// The debugger records CW/SW/TW/MXCSR and the queue and graph arrays.
// The residual x87 register bytes were not captured.
#[test]
#[ignore = "requires FPARKAN_CONTROL_DRIVE_SELECTION_REPLAY pointing to a live trace"]
fn second_live_queue_matches_original() {
    let path = std::env::var_os("FPARKAN_CONTROL_DRIVE_SELECTION_REPLAY")
        .expect("set FPARKAN_CONTROL_DRIVE_SELECTION_REPLAY to the trace TSV");
    let trace = std::fs::read_to_string(path).unwrap();
    let count = 53usize;
    let mut incoming = [0; 2809];
    let mut seen = [false; 53];
    for (name, row) in trace
        .lines()
        .filter(|line| line.starts_with("WEIGHTS\t"))
        .map(fields)
    {
        assert_eq!(name, "WEIGHTS");
        assert_eq!(row.len(), 1 + count * 2);
        let index = row[0] as usize;
        assert!(
            index < count && !std::mem::replace(&mut seen[index], true),
            "duplicate or invalid weight row {index}"
        );
        let start = index * count;
        incoming[start..start + count].copy_from_slice(&row[1 + count..]);
    }
    assert!(seen.into_iter().all(|value| value));

    let groups = groups(&trace);
    assert_eq!(groups.len(), 2);
    for (seq, group) in groups.iter().enumerate() {
        let input = only(group, "ROUTE_IN", 8);
        let output = only(group, "ROUTE_OUT", 3);
        assert_eq!((input[0], output[0]), (seq as u32, seq as u32));
        only(group, "ROUTE_ACTIVE", 39);
        only(group, "ROUTE_VELOCITY", 6);
        for side in ["IN", "OUT"] {
            only(group, &format!("ROUTE_{side}_QUEUE"), 10);
            let fp = only(group, &format!("ROUTE_{side}_FP"), 4);
            assert_eq!((fp[0], fp[2]), (0x007f, 0xffff));
            for kind in ["PREDECESSORS", "DISTANCES", "VISITED"] {
                only(group, &format!("ROUTE_{side}_{kind}"), count);
            }
        }
        let references = &group["ROUTE_REFERENCE"];
        assert_eq!(references.len(), input[7] as usize);
        for (index, reference) in references.iter().enumerate() {
            assert_eq!(reference.len(), 28);
            assert_eq!(reference[0], index as u32);
        }
    }

    let group = &groups[1];
    let input = only(group, "ROUTE_IN", 8);
    let output = only(group, "ROUTE_OUT", 3);
    assert_eq!((input[0], input[3], output[0], output[1]), (1, 8, 1, 8));
    let queue_in = only(group, "ROUTE_IN_QUEUE", 10);
    assert_eq!((queue_in[0], queue_in[1]), (0, 8));
    let mut state = history(input[3], queue_in[0], queue_in[1], &queue_in[2..]);
    let predecessors_in = only(group, "ROUTE_IN_PREDECESSORS", count);
    let distances_in = only(group, "ROUTE_IN_DISTANCES", count);
    let visited_in = only(group, "ROUTE_IN_VISITED", count);
    let mut predecessors: [u32; 64] =
        std::array::from_fn(|i| if i < count { predecessors_in[i] } else { 0 });
    let mut distances: [u32; 64] =
        std::array::from_fn(|i| if i < count { distances_in[i] } else { 0 });
    let mut visited: [u8; 64] = std::array::from_fn(|i| {
        if i < count {
            visited_in[i].try_into().unwrap()
        } else {
            0
        }
    });
    let fp_in = only(group, "ROUTE_IN_FP", 4);
    let fp_out = only(group, "ROUTE_OUT_FP", 4);
    let fp = X87Stack {
        status: fp_in[1].try_into().unwrap(),
        tags: fp_in[2].try_into().unwrap(),
        ..X87Stack::EMPTY
    };

    // Establish the current-state branch with the recorded active record,
    // velocities, contact rows, references and action.
    let active: [u32; 39] = only(group, "ROUTE_ACTIVE", 39).try_into().unwrap();
    let velocity = only(group, "ROUTE_VELOCITY", 6);
    let contacts: Vec<_> = group["ROUTE_REFERENCE"]
        .iter()
        .map(|row| SupportMember {
            words: row[24..28].try_into().unwrap(),
        })
        .collect();
    let references: Vec<_> = group["ROUTE_REFERENCE"]
        .iter()
        .map(|row| SupportReference {
            words: row[1..24].try_into().unwrap(),
        })
        .collect();
    let mut predicate_fp = fp;
    assert!(drive_state_matches_1000(
        &active,
        velocity[..3].try_into().unwrap(),
        velocity[3..].try_into().unwrap(),
        &contacts,
        &references,
        input[7],
        input[6],
        &mut predicate_fp,
    )
    .unwrap());
    assert_eq!(
        (u32::from(predicate_fp.status), u32::from(predicate_fp.tags)),
        (fp_in[1], fp_in[2])
    );

    let mut stack = fp;
    let mut allocator = Allocator {
        allocations: 0,
        releases: 0,
        fail: false,
    };
    build_drive_queue_4f50(
        &mut state,
        count as u32,
        8,
        1,
        &mut DriveRouteGraph {
            count: count as u32,
            incoming: &incoming,
            predecessors: &mut predecessors,
            distances: &mut distances,
            visited: &mut visited,
        },
        &mut stack,
        &mut allocator,
    )
    .unwrap();
    let queue_out = only(group, "ROUTE_OUT_QUEUE", 10);
    assert_eq!((state.length, state.capacity), (queue_out[0], queue_out[1]));
    let backing = state.backing.unwrap();
    assert_eq!(
        &backing[..state.length as usize],
        &[9, 10, 11, 12, 13, 14, 8]
    );
    assert_eq!(&backing[..queue_out[1] as usize], &queue_out[2..]);
    assert_eq!(
        &predecessors[..count],
        only(group, "ROUTE_OUT_PREDECESSORS", count)
    );
    assert_eq!(
        &distances[..count],
        only(group, "ROUTE_OUT_DISTANCES", count)
    );
    let expected_visited: Vec<u8> = only(group, "ROUTE_OUT_VISITED", count)
        .iter()
        .map(|&v| v.try_into().unwrap())
        .collect();
    assert_eq!(&visited[..count], expected_visited.as_slice());
    assert_eq!(
        (u32::from(stack.status), u32::from(stack.tags)),
        (fp_out[1], fp_out[2])
    );
    assert_eq!(fp_in[3], fp_out[3]);
    assert_eq!((allocator.allocations, allocator.releases), (0, 0));
}
