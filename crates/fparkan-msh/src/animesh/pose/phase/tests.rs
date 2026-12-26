use super::*;

mod native;

const PAIRS: [[u32; 2]; 2] = [[0x3e800000, 0x3f000000], [0x3f400000, 0x3f800000]];
const FIRST_EQUAL: [[u32; 2]; 2] = [[0x3e800000, 0x3e800000], [0x3f400000, 0x3f800000]];
const BOTH_EQUAL: [[u32; 2]; 2] = [[0x3e800000, 0x3e800000], [0x3f400000, 0x3f400000]];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    None,
    Store,
    Invalidate,
    Metric,
}

fn real(significand: u64, exponent: u16) -> [u8; 10] {
    let mut bytes = [0; 10];
    bytes[..8].copy_from_slice(&significand.to_le_bytes());
    bytes[8..].copy_from_slice(&exponent.to_le_bytes());
    bytes
}

fn initial_stack() -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3f812345);
    stack
}

// The values and complete FPU images were checked against the GOG DLL.
#[test]
fn node_phase_matches_native_words_and_fpu() {
    struct Case {
        index: u32,
        pairs: [[u32; 2]; 2],
        old: u32,
        alpha: u32,
        weight: u32,
        change: Change,
        eax: u32,
        status: u16,
        dead: [u8; 10],
        metric: u32,
    }
    const QUARTER: [u8; 10] = [0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x80, 0xfd, 0x3f];
    const THREE_QUARTERS: [u8; 10] = [0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0xc0, 0xfe, 0x3f];
    const NEG_ZERO: [u8; 10] = [0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x80];
    let case = |index, pairs, old, alpha, weight, change, eax, status, dead, metric| Case {
        index,
        pairs,
        old,
        alpha,
        weight,
        change,
        eax,
        status,
        dead,
        metric,
    };
    use Change::*;
    let cases = [
        case(
            1, PAIRS, 0x3e800000, 0x3e800000, 0x3f600000, None, 0x7800, 0x7800, QUARTER, 0,
        ),
        case(
            1, PAIRS, 0x3e800000, 0x3f000000, 0x3f600000, Invalidate, 0x130, 0x3900, QUARTER, 0,
        ),
        case(
            2,
            FIRST_EQUAL,
            0x3e800000,
            0x3f000000,
            0x3f600000,
            Invalidate,
            0x260,
            0x3900,
            THREE_QUARTERS,
            0,
        ),
        case(
            1,
            BOTH_EQUAL,
            0x3e800000,
            0x3f000000,
            0x3f600000,
            Store,
            0x3f607800,
            0x7800,
            THREE_QUARTERS,
            0,
        ),
        case(
            1, PAIRS, 0x3e800000, 0x7fc12345, 0x3f600000, None, 0x7d01, 0x7d01, QUARTER, 0,
        ),
        case(
            1, PAIRS, 0x80000000, 0, 0x3f600000, None, 0x7800, 0x7800, NEG_ZERO, 0,
        ),
        case(
            216, PAIRS, 0x3e800000, 0x3e800000, 0x3f600000, None, 0x17800, 0x7800, QUARTER, 0,
        ),
        case(
            216,
            BOTH_EQUAL,
            0x3e800000,
            0x3f000000,
            0x3f601234,
            Store,
            0x3f607800,
            0x7800,
            THREE_QUARTERS,
            0,
        ),
        case(
            216, PAIRS, 0x3e800000, 0x3f000000, 0x3f600000, Invalidate, 0x10080, 0x3900, QUARTER, 0,
        ),
        case(
            1,
            PAIRS,
            0x3e800000,
            0x7f812345,
            0,
            Metric,
            0x12340000,
            0x3801,
            real(0xc123450000000000, 0x7fff),
            0x7fc12345,
        ),
        case(
            1,
            PAIRS,
            0x3e800000,
            1,
            0,
            Metric,
            0x12340000,
            0x3802,
            real(0x8000000000000000, 0x3f6a),
            1,
        ),
        case(
            1, PAIRS, 0x3e800000, 0x80000000, 0, Metric, 0x12340000, 0x3800, NEG_ZERO, 0x80000000,
        ),
    ];
    for (i, c) in cases.into_iter().enumerate() {
        let template = NodePosePhase {
            phase_words: c.pairs,
            alpha: c.old,
            weight: 0x3eaaaaab,
            metric_128: 0x3f123456,
        };
        let mut phases = vec![template; 224];
        let mut caches = vec![
            PoseNodeCache {
                flags: 0x0c,
                valid: 0xa5
            };
            224
        ];
        let mut pose = PoseInterpolation {
            phase_words: [[1, 2], [3, 4]],
            alpha: 5,
            weight: 6,
            dirty: 0x53,
        };
        let mut expected_phases = phases.clone();
        let mut expected_caches = caches.clone();
        let mut expected_pose = pose;
        let node = &mut expected_phases[c.index as usize];
        if c.change == Store || c.change == Invalidate {
            node.alpha = c.alpha;
            node.weight = c.weight;
        }
        if c.change == Invalidate {
            expected_caches[c.index as usize].valid = 0;
            expected_pose.dirty = 1;
        }
        if c.change == Metric {
            node.metric_128 = c.metric;
        }
        let mut stack = initial_stack();
        let mut expected_stack = stack;
        expected_stack.status = c.status;
        expected_stack.st[7] = c.dead;
        let eax = if c.change == Metric {
            set_node_metric_56a0(&mut phases, &mut stack, c.index, c.alpha, 0x12340000)
        } else {
            set_node_sample_5630(
                &mut pose,
                &mut caches,
                &mut phases,
                &mut stack,
                c.index,
                c.alpha,
                c.weight,
            )
        }
        .unwrap();
        assert_eq!(eax, c.eax, "case {i} EAX");
        assert_eq!(phases, expected_phases, "case {i} phases");
        assert_eq!(caches, expected_caches, "case {i} caches");
        assert_eq!(pose, expected_pose, "case {i} mesh");
        assert_eq!(stack, expected_stack, "case {i} FPU");
    }
}

#[test]
fn invalid_node_is_rejected_before_state_changes() {
    let mut pose = PoseInterpolation {
        phase_words: PAIRS,
        alpha: 0,
        weight: 0,
        dirty: 0x53,
    };
    let old_pose = pose;
    let mut caches = [PoseNodeCache {
        flags: 0,
        valid: 0xa5,
    }];
    let mut phases = [NodePosePhase {
        phase_words: PAIRS,
        alpha: 0,
        weight: 0,
        metric_128: 0,
    }];
    let mut stack = initial_stack();
    let old_stack = stack;
    assert!(
        set_node_sample_5630(&mut pose, &mut caches, &mut phases, &mut stack, 1, 1, 2).is_err()
    );
    assert!(set_node_metric_56a0(&mut phases, &mut stack, u32::MAX, 1, 0).is_err());
    assert_eq!(pose, old_pose);
    assert_eq!(stack, old_stack);
    assert_eq!(caches[0].valid, 0xa5);
    assert_eq!(phases[0].metric_128, 0);
}
