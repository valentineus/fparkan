use super::*;

const IMAGE: u32 = 0x1000_0000;
const BUILDING: u32 = 0x10000;
const AGENT: u32 = 0x20000;
const TABLE: u32 = 0x30000;
const SP: u32 = 0x40080;

fn fixture() -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(BUILDING, vec![0; 0x34 / 4]);
    heap.blocks.insert(AGENT, vec![TABLE]);
    heap.blocks
        .insert(TABLE, vec![0, 0, IMAGE + 0x17510, IMAGE + 0x17570]);
    heap.blocks.insert(SP - 0x20, vec![0xaaaa_aaaa; 0x40 / 4]);
    for (address, value) in [
        (BUILDING + 0x30, AGENT),
        (SP, 0x1234_5678),
        (SP + 4, BUILDING),
        (SP + 8, 0x5566),
        (SP + 12, 0x7788),
    ] {
        heap.set_word(address, value, 0);
    }
    heap
}

#[test]
fn getter_forwards_live_agent_and_returns_with_stdcall_cleanup() {
    let mut heap = fixture();
    let result = get_parent_334a0(&mut heap, IMAGE, SP, 0x9999, |heap, call| {
        assert_eq!(
            call,
            BuildingParentCall {
                receiver: AGENT,
                table: TABLE,
                method: IMAGE + 0x17570,
                eax: AGENT,
                ecx: TABLE,
                edx: 0x9999,
                esp: SP - 8,
            }
        );
        assert_eq!(heap.word(call.esp, 0), IMAGE + 0x334ad);
        assert_eq!(heap.word(call.esp + 4, 0), AGENT);
        heap.set_word(SP, 0x8765, 0);
        Ok::<_, ()>(BuildingParentRegisters {
            eax: 0xabcdef,
            ecx: 1,
            edx: 2,
            esp: call.esp + 8,
            eip: heap.word(call.esp, 0),
        })
    })
    .unwrap();
    assert_eq!(
        result,
        BuildingParentOutcome::Returned(BuildingParentRegisters {
            eax: 0xabcdef,
            ecx: 1,
            edx: 2,
            esp: SP + 8,
            eip: 0x8765,
        })
    );
}

#[test]
fn setter_pushes_joint_parent_and_receiver_and_preserves_callback_registers() {
    let mut heap = fixture();
    let result = set_parent_33480(&mut heap, IMAGE, SP, |heap, call| {
        assert_eq!(
            call,
            BuildingParentCall {
                receiver: AGENT,
                table: TABLE,
                method: IMAGE + 0x17510,
                eax: AGENT,
                ecx: TABLE,
                edx: 0x5566,
                esp: SP - 16,
            }
        );
        assert_eq!(
            (0..4)
                .map(|i| heap.word(call.esp + i * 4, 0))
                .collect::<Vec<_>>(),
            [IMAGE + 0x33497, AGENT, 0x5566, 0x7788]
        );
        Ok::<_, ()>(BuildingParentRegisters {
            eax: 0x8000_0001,
            ecx: 3,
            edx: 4,
            esp: call.esp + 16,
            eip: heap.word(call.esp, 0),
        })
    })
    .unwrap();
    assert_eq!(
        result,
        BuildingParentOutcome::Returned(BuildingParentRegisters {
            eax: 0x8000_0001,
            ecx: 3,
            edx: 4,
            esp: SP + 16,
            eip: 0x1234_5678,
        })
    );
}

#[test]
fn setter_reads_the_agent_before_pushing_the_parent() {
    let mut heap = fixture();
    // Building +0x30 aliases the next PUSH destination at SP-8.
    heap.set_word(SP + 4, SP - 0x38, 0);
    heap.set_word(SP - 8, AGENT, 0);
    let result = set_parent_33480(&mut heap, IMAGE, SP, |heap, call| {
        assert_eq!(call.receiver, AGENT);
        assert_eq!(heap.word(SP - 8, 0), 0x5566);
        assert_eq!(heap.word(SP - 12, 0), AGENT);
        Ok::<_, ()>(BuildingParentRegisters {
            eax: 0,
            ecx: 0,
            edx: 0,
            esp: call.esp + 16,
            eip: heap.word(call.esp, 0),
        })
    })
    .unwrap();
    assert!(matches!(result, BuildingParentOutcome::Returned(_)));
}

#[test]
fn an_altered_virtual_return_bypasses_the_building_ret() {
    let mut heap = fixture();
    let result = set_parent_33480(&mut heap, IMAGE, SP, |heap, call| {
        heap.set_word(call.esp, 0xface_0000, 0);
        Ok::<_, ()>(BuildingParentRegisters {
            eax: 5,
            ecx: 6,
            edx: 7,
            esp: call.esp + 16,
            eip: heap.word(call.esp, 0),
        })
    })
    .unwrap();
    assert_eq!(
        result,
        BuildingParentOutcome::Transferred(BuildingParentRegisters {
            eax: 5,
            ecx: 6,
            edx: 7,
            esp: SP,
            eip: 0xface_0000,
        })
    );
}

#[test]
fn faults_and_call_errors_keep_the_preceding_stack_writes() {
    let mut heap = fixture();
    heap.set_word(BUILDING + 0x30, 0, 0);
    let result = set_parent_33480(&mut heap, IMAGE, SP, |_, _| -> Result<_, u32> {
        panic!("call")
    });
    assert_eq!(
        result,
        Err(BuildingParentError::Access {
            site: 0x33492,
            address: 0
        })
    );
    assert_eq!(
        (
            heap.word(SP - 12, 0),
            heap.word(SP - 8, 0),
            heap.word(SP - 4, 0)
        ),
        (0, 0x5566, 0x7788)
    );

    let mut heap = fixture();
    let result = get_parent_334a0(&mut heap, IMAGE, SP, 0, |_, _| Err(42));
    assert_eq!(
        result,
        Err(BuildingParentError::Call {
            site: 0x334aa,
            error: 42
        })
    );
    assert_eq!(heap.word(SP - 8, 0), IMAGE + 0x334ad);
}
