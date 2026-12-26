use super::*;

fn rows(trace: &str, name: &str) -> Vec<Vec<u32>> {
    trace
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            (fields.next()? == name).then(|| {
                fields
                    .map(|v| u32::from_str_radix(v, 16).unwrap())
                    .collect()
            })
        })
        .collect()
}

fn one<'a>(rows: &'a [Vec<u32>], size: usize) -> &'a [u32] {
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].len(), size);
    &rows[1]
}

// The capture observes the +4f50 boundary after the current-state predicate.
// Its active record and reference rows establish the +51c0 current branch.
#[test]
#[ignore = "requires FPARKAN_CONTROL_DRIVE_SELECTION_REPLAY pointing to a live trace"]
fn second_live_current_branch_matches_original() {
    let path = std::env::var_os("FPARKAN_CONTROL_DRIVE_SELECTION_REPLAY")
        .expect("set FPARKAN_CONTROL_DRIVE_SELECTION_REPLAY to the trace TSV");
    let trace = std::fs::read_to_string(path).unwrap();
    let mut groups = Vec::new();
    let mut seen = [false; 53];
    for row in rows(&trace, "STATE") {
        assert_eq!(row.len(), 40);
        let i = row[0] as usize;
        assert!(i < seen.len() && !std::mem::replace(&mut seen[i], true));
        if groups.len() <= i {
            groups.resize_with(i + 1, || support_group([0; 39], [[0; 4]; 4]));
        }
        groups[i].words.copy_from_slice(&row[1..]);
        groups[i].members.clear();
    }
    assert!(seen.into_iter().all(|v| v));
    assert_eq!(groups.len(), 53);
    let inputs = rows(&trace, "ROUTE_IN");
    let input = one(&inputs, 8);
    let outputs = rows(&trace, "ROUTE_OUT");
    let output = one(&outputs, 3);
    assert_eq!((input[0], input[3], output[0], output[1]), (1, 8, 1, 8));
    let active_rows = rows(&trace, "ROUTE_ACTIVE");
    let active: [u32; 39] = one(&active_rows, 39).try_into().unwrap();
    let velocities = rows(&trace, "ROUTE_VELOCITY");
    let velocity = one(&velocities, 6);
    let references = rows(&trace, "ROUTE_REFERENCE");
    assert_eq!(references.len(), 4);
    let references = &references[2..];
    assert_eq!(references.len(), input[7] as usize);
    let mut reference_words = Vec::new();
    for (i, row) in references.iter().enumerate() {
        assert_eq!((row.len(), row[0]), (28, i as u32));
        reference_words.push(SupportReference {
            words: row[1..24].try_into().unwrap(),
        });
        groups[8].members.push(SupportMember {
            words: row[24..28].try_into().unwrap(),
        });
    }
    let queue_rows = rows(&trace, "ROUTE_IN_QUEUE");
    let queue = one(&queue_rows, 10);
    assert_eq!((queue[0], queue[1]), (0, 8));
    let mut history = ActivationHistory {
        state_index: input[3],
        backing: Some(queue[2..].to_vec()),
        length: queue[0],
        capacity: queue[1],
        physical_count: 53,
        current: ActivationRecord {
            words: active,
            contacts: ActiveSupportContacts::Group(8),
        },
    };
    let mut support = SupportState {
        default_key: [0; 5],
        contact_count: 2,
        group_count: 53,
        physical_group_count: 53,
        groups,
        fallback: support_group([0; 39], [[0; 4]; 4]),
        references: reference_words,
        reference_count: 2,
        reference_capacity: 2,
        scale: [0; 3],
    };
    let before = support.groups.clone();
    let mut incoming = [0; 2809];
    let mut seen = [false; 53];
    for row in rows(&trace, "WEIGHTS") {
        assert_eq!(row.len(), 107);
        let i = row[0] as usize;
        assert!(i < 53 && !std::mem::replace(&mut seen[i], true));
        incoming[i * 53..(i + 1) * 53].copy_from_slice(&row[54..]);
    }
    assert!(seen.into_iter().all(|v| v));
    let pred_rows = rows(&trace, "ROUTE_IN_PREDECESSORS");
    let distance_rows = rows(&trace, "ROUTE_IN_DISTANCES");
    let visited_rows = rows(&trace, "ROUTE_IN_VISITED");
    let pred = one(&pred_rows, 53);
    let dist = one(&distance_rows, 53);
    let visit = one(&visited_rows, 53);
    let mut predecessors = pred.to_vec();
    let mut distances = dist.to_vec();
    let mut visited: Vec<u8> = visit.iter().map(|&v| v.try_into().unwrap()).collect();
    let fp_rows = rows(&trace, "ROUTE_IN_FP");
    let fp = one(&fp_rows, 4);
    assert_eq!((fp[0], fp[2]), (0x007f, 0xffff));
    let mut stack = X87Stack {
        status: fp[1].try_into().unwrap(),
        tags: fp[2].try_into().unwrap(),
        ..X87Stack::EMPTY
    };
    let selected = select_drive_state_51c0(
        &mut history,
        &mut support,
        &mut DriveRouteGraph {
            count: 53,
            incoming: &incoming,
            predecessors: &mut predecessors,
            distances: &mut distances,
            visited: &mut visited,
        },
        velocity[..3].try_into().unwrap(),
        velocity[3..].try_into().unwrap(),
        input[6],
        &mut stack,
        &mut Allocator,
    )
    .unwrap();
    assert_eq!(selected, Some(DriveRecordSelection::Physical(8)));
    assert_eq!(
        history.current,
        ActivationRecord {
            words: active,
            contacts: ActiveSupportContacts::Group(8)
        }
    );
    // The authored timer is the infinite sentinel and is preserved by this branch.
    assert_eq!(before[8].words[37], u32::MAX);
    assert_eq!(support.groups, before);
    let queue_rows = rows(&trace, "ROUTE_OUT_QUEUE");
    let queue = one(&queue_rows, 10);
    assert_eq!((history.length, history.capacity), (queue[0], queue[1]));
    assert_eq!(history.backing.as_ref().unwrap(), &queue[2..]);
    for (name, actual) in [
        ("ROUTE_OUT_PREDECESSORS", &predecessors),
        ("ROUTE_OUT_DISTANCES", &distances),
    ] {
        let expected = rows(&trace, name);
        assert_eq!(actual.as_slice(), one(&expected, 53));
    }
    let expected_visited_rows = rows(&trace, "ROUTE_OUT_VISITED");
    let expected_visited: Vec<u8> = one(&expected_visited_rows, 53)
        .iter()
        .map(|&v| v.try_into().unwrap())
        .collect();
    assert_eq!(visited, expected_visited);
    let fp_out_rows = rows(&trace, "ROUTE_OUT_FP");
    let fp_out = one(&fp_out_rows, 4);
    assert_eq!(
        (
            fp_out[0],
            u32::from(stack.status),
            u32::from(stack.tags),
            fp[3]
        ),
        (fp[0], fp_out[1], fp_out[2], fp_out[3])
    );
}
