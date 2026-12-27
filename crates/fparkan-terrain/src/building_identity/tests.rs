use super::*;

fn fixture() -> Heap {
    let mut heap = Heap::default();
    for (address, words) in [(0x1000, 16), (0x2000, 1), (0x3000, 11)] {
        heap.blocks.insert(address, vec![0; words]);
    }
    heap.set_word(0x1030, 0x2000, 0);
    heap.set_word(0x2000, 0x3000, 0);
    heap.set_word(0x3024, 0x4000, 0);
    heap
}

#[test]
fn identity_tail_call_preserves_registers_and_result() {
    let mut heap = fixture();
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3fc0_0000);
    let saved = stack.clone();
    let eax = identity_33540(
        &mut heap,
        &mut stack,
        0x1000,
        0x1234_5678,
        |heap, stack, receiver, table, method, edx| {
            assert_eq!(
                (receiver, table, method, edx),
                (0x2000, 0x3000, 0x4000, 0x1234_5678)
            );
            assert_eq!(*stack, saved);
            heap.set_word(receiver, 0x5555_5555, 0);
            0x8000_0001
        },
    );
    assert_eq!(eax, 0x8000_0001);
    assert_eq!(heap.word(0x2000, 0), 0x5555_5555);
    assert_eq!(stack, saved);
}

#[test]
fn setter_dispatches_value_and_preserves_callee_result() {
    let mut heap = fixture();
    heap.set_word(0x3028, 0x4004, 0);
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3fc0_0000);
    let saved = stack;
    let result = set_identity_33550(
        &mut heap,
        &mut stack,
        0x1000,
        0x8000_0000,
        |_, _, owner, table, method, value| {
            assert_eq!(
                (owner, table, method, value),
                (0x2000, 0x3000, 0x4004, 0x8000_0000)
            );
            0x1234_5678
        },
    );
    assert_eq!(result, 0x1234_5678);
    assert_eq!(stack, saved);
}

#[test]
#[ignore = "requires x86 GOG oracle"]
fn native_setter() {
    let exe = std::env::var_os("FPARKAN_ANIMESH_NODE_LOOKUP_ORACLE").unwrap();
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let output = std::process::Command::new(exe).arg(root).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    let native: Vec<_> = text.lines().filter(|line| line.starts_with("U ")).collect();
    let mut heap = fixture();
    heap.set_word(0x3028, 0x4004, 0);
    heap.blocks.insert(0x2000, vec![0; 0x130 / 4]);
    heap.set_word(0x2000, 0x3000, 0);
    heap.set_word(0x2124, 0xa5a5_a5a5, 0);
    let mut stack = X87Stack::EMPTY;
    let saved_stack = stack;
    let mut actual = Vec::new();
    for value in [0, 1, 0x8000_0000, 0x7fc1_2345, u32::MAX] {
        let mut expected = heap.clone();
        expected.set_word(0x2120, value, 0);
        let result = set_identity_33550(
            &mut heap,
            &mut stack,
            0x1000,
            value,
            |heap, _, owner, table, method, value| {
                assert_eq!((owner, table, method), (0x2000, 0x3000, 0x4004));
                heap.set_word(owner + 0x120, value, 0);
                owner
            },
        );
        assert_eq!(result, 0x2000);
        assert_eq!(heap, expected);
        assert_eq!(stack, saved_stack);
        let stored = heap.word(0x2120, 0);
        let normalized_eax = if result == 0x2000 {
            0x6000_0000
        } else {
            result
        };
        actual.push(format!("U {stored:08x} {normalized_eax:08x}"));
    }
    assert_eq!(native, actual);
}

#[test]
#[ignore = "requires x86 GOG oracle"]
fn native_identity() {
    let exe = std::env::var_os("FPARKAN_ANIMESH_NODE_LOOKUP_ORACLE").unwrap();
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let output = std::process::Command::new(exe).arg(root).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    let native = text.lines().find(|line| line.starts_with("T ")).unwrap();
    let mut heap = fixture();
    let mut stack = X87Stack::EMPTY;
    let mut registers = (0, 0, 0);
    let eax = identity_33540(
        &mut heap,
        &mut stack,
        0x1000,
        0x1234_5678,
        |_, _, receiver, table, method, edx| {
            assert_eq!((receiver, table, method), (0x2000, 0x3000, 0x4000));
            registers = (1, 2, edx);
            0x8000_0001
        },
    );
    assert_eq!(
        format!(
            "T {eax:08x} {:08x} {:08x} {:08x}",
            registers.0, registers.1, registers.2
        ),
        native
    );
}
