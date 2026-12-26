use super::*;

mod native;

const OLD: [[u32; 2]; 2] = [[0x3f800000, 0x40000000], [0x40400000, 0x40800000]];

fn real(significand: u64, exponent: u16) -> [u8; 10] {
    let mut bytes = [0; 10];
    bytes[..8].copy_from_slice(&significand.to_le_bytes());
    bytes[8..].copy_from_slice(&exponent.to_le_bytes());
    bytes
}

// Each comparison position, unordered continuation and signed zero were
// checked on the GOG DLL with one lower live x87 register.
#[test]
fn endpoint_comparisons_preserve_native_words_and_fpu() {
    let mut cases = Vec::new();
    cases.push((OLD, OLD, false, 0x7800, real(0x8000000000000000, 0x4001)));
    for (slot, last) in [
        (0, real(0x8000000000000000, 0x3fff)),
        (1, real(0x8000000000000000, 0x4000)),
        (2, real(0xc000000000000000, 0x4000)),
        (3, real(0x8000000000000000, 0x4001)),
    ] {
        let mut new = OLD;
        new[slot / 2][slot % 2] = 0x3f000000;
        cases.push((OLD, new, true, 0x3800, last));
    }
    let mut old_zero = OLD;
    old_zero[0][0] = 0x80000000;
    let mut new_zero = old_zero;
    new_zero[0][0] = 0;
    cases.push((
        old_zero,
        new_zero,
        false,
        0x7800,
        real(0x8000000000000000, 0x4001),
    ));
    for nan in [0x7fc12345, 0x7f812345] {
        let mut old = OLD;
        old[0][0] = nan;
        let mut new = old;
        new[0][0] = 0x3f000000;
        cases.push((old, new, false, 0x7801, real(0x8000000000000000, 0x4001)));
        new[0][0] = 0x7fc54321;
        new[0][1] = 0x3f000000;
        cases.push((old, new, true, 0x3801, real(0x8000000000000000, 0x4000)));
    }

    for (case, (old, new, changed, status, last)) in cases.into_iter().enumerate() {
        let phase = NodePosePhase {
            phase_words: old,
            alpha: 0x12345678,
            weight: 0x89abcdef,
            metric_128: 0x7fc12345,
        };
        let mut phases = vec![phase; 224];
        let cache = PoseNodeCache {
            flags: 0x0c,
            valid: 0xa5,
        };
        let mut caches = vec![cache; 224];
        let mut pose = PoseInterpolation {
            phase_words: [[1, 2], [3, 4]],
            alpha: 5,
            weight: 6,
            dirty: 0x53,
        };
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0x3f812345);
        let mut expected_stack = stack;
        expected_stack.status = status;
        expected_stack.st[7] = last;
        let mut expected_pose = pose;
        let mut expected_phases = phases.clone();
        let mut expected_caches = caches.clone();
        if changed {
            expected_pose.dirty = 1;
            expected_phases[216].phase_words = new;
            expected_caches[216].valid = 0;
        }
        let eax =
            set_node_endpoints_56c0(&mut pose, &mut caches, &mut phases, &mut stack, 216, new)
                .unwrap();
        let offset = 216_u32 * 0x130;
        let expected_eax = if changed {
            offset
        } else {
            (offset & 0xffff0000) | u32::from(status)
        };
        assert_eq!(eax, expected_eax, "case {case} EAX");
        assert_eq!(pose, expected_pose, "case {case} mesh");
        assert_eq!(phases, expected_phases, "case {case} phases");
        assert_eq!(caches, expected_caches, "case {case} caches");
        assert_eq!(stack, expected_stack, "case {case} FPU");
    }
}

#[test]
fn missing_node_does_not_change_state() {
    for (phase_count, cache_count) in [(0, 1), (1, 0)] {
        let mut phases = vec![
            NodePosePhase {
                phase_words: OLD,
                alpha: 0,
                weight: 0,
                metric_128: 0,
            };
            phase_count
        ];
        let mut caches = vec![PoseNodeCache { flags: 7, valid: 9 }; cache_count];
        let mut pose = PoseInterpolation {
            phase_words: OLD,
            alpha: 0,
            weight: 0,
            dirty: 0x53,
        };
        let mut stack = X87Stack::EMPTY;
        let before = (phases.clone(), caches.clone(), pose, stack);
        assert!(
            set_node_endpoints_56c0(&mut pose, &mut caches, &mut phases, &mut stack, 0, OLD,)
                .is_err()
        );
        assert_eq!((phases, caches, pose, stack), before);
    }
}

#[test]
fn node_24_turret_endpoint_arguments() {
    let phase = NodePosePhase {
        phase_words: OLD,
        alpha: 0x1234,
        weight: 0x5678,
        metric_128: 0,
    };
    let mut phases = [phase; 25];
    let mut caches = [PoseNodeCache { flags: 0, valid: 1 }; 25];
    let mut pose = PoseInterpolation {
        phase_words: OLD,
        alpha: 0,
        weight: 0,
        dirty: 0,
    };
    let mut stack = X87Stack::EMPTY;
    // AutoDemo's later pose-cache capture contains these endpoints for node 24.
    // The prior phase words above are constructed for the setter call.
    let endpoints = [[0xbf800000, 0xbf800000], [0x41400000, 0x41600000]];
    assert_eq!(
        set_node_endpoints_56c0(
            &mut pose,
            &mut caches,
            &mut phases,
            &mut stack,
            24,
            endpoints,
        )
        .unwrap(),
        24 * 0x130
    );
    assert_eq!(phases[24].phase_words, endpoints);
    assert_eq!((caches[23].valid, caches[24].valid, pose.dirty), (1, 0, 1));
    assert_eq!((phases[24].alpha, phases[24].weight), (0x1234, 0x5678));
}
