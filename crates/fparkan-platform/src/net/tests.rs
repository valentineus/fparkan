use std::cell::RefCell;

use super::HostJoin;
use crate::oracle::{compare, compare_abi};

// GOG SHA-256 9193e9436064b0b3044f7e5f22b985e196e5ec96d0fa873e82d56b35ec32faad
const MODULE: &str = "Net.dll";
const INSTANCE: u32 = 0x81234567;
const HOST_MODE: u32 = 0x89abcdef;
const SELECTED: u32 = 0xcafed00d;
const HWND: u32 = 0xba987654;
const PARENT: u32 = 0x10203040;
const UNSET: u32 = u32::MAX;
const MESSAGE_OFFSET: usize = 32;
const EVENT_COUNT_OFFSET: usize = 80;
const EVENT_OFFSET: usize = 84;
const REPLY_OFFSET: usize = 244;

type Message = [u32; 3];
type Event = [u32; 8];

struct Case {
    input: Vec<u8>,
    output: Vec<u8>,
    eax: u32,
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn set_words(bytes: &mut [u8], offset: usize, words: &[u32]) {
    let end = offset + words.len() * 4;
    let (slots, _) = bytes[offset..end].as_chunks_mut::<4>();
    for (slot, value) in slots.iter_mut().zip(words) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}

fn getter_inputs() -> Vec<Vec<u8>> {
    [0, 1, 2, u32::MAX, 0x80000000, HOST_MODE]
        .into_iter()
        .map(|mode| {
            let mut bytes = vec![0xa5; 12];
            set_words(&mut bytes, 4, &[mode]);
            bytes
        })
        .collect()
}

fn run_getter(bytes: &mut [u8]) -> u32 {
    HostJoin {
        instance: INSTANCE,
        host_mode: word(bytes, 4),
        selected: SELECTED,
    }
    .net_get_host_mode()
}

fn new_packet(selected: u32, messages: &[Message], callback_result: u32) -> Vec<u8> {
    let mut packet = vec![0xa5; 260];
    set_words(
        &mut packet,
        0,
        &[
            INSTANCE,
            HOST_MODE,
            selected,
            HWND,
            PARENT,
            messages.len() as u32,
            if messages.is_empty() {
                UNSET
            } else {
                0x5aa51234
            },
            callback_result,
        ],
    );
    for (index, message) in messages.iter().enumerate() {
        set_words(&mut packet, MESSAGE_OFFSET + 12 * index, message);
    }
    packet
}

fn write_result(
    packet: &mut [u8],
    host_mode: u32,
    selected: u32,
    events: &[Event],
    replies: &[u32],
) {
    assert!(events.len() <= 5);
    assert!(replies.len() <= 4);
    set_words(packet, 4, &[host_mode, selected]);
    set_words(packet, EVENT_COUNT_OFFSET, &[events.len() as u32]);
    for (index, event) in events.iter().enumerate() {
        set_words(packet, EVENT_OFFSET + 32 * index, event);
    }
    set_words(packet, REPLY_OFFSET, replies);
}

fn dispatch_message(
    state: &mut HostJoin,
    hwnd: u32,
    [message, wparam, lparam]: Message,
    callback_result: u32,
    events: &mut Vec<Event>,
) -> u32 {
    let events = RefCell::new(events);
    state.host_join_dialog(
        hwnd,
        message,
        wparam,
        lparam,
        |state, hwnd, result| {
            events
                .borrow_mut()
                .push([2, hwnd, result, 0, 0, 0, state.host_mode, state.selected]);
            callback_result
        },
        |state, hwnd| {
            events
                .borrow_mut()
                .push([3, hwnd, 0, 0, 0, 0, state.host_mode, state.selected]);
            callback_result
        },
    )
}

fn run_dialog(packet: &mut [u8], select: bool) -> u32 {
    let mut state = HostJoin {
        instance: word(packet, 0),
        host_mode: word(packet, 4),
        selected: word(packet, 8),
    };
    let hwnd = word(packet, 12);
    let count = word(packet, 20) as usize;
    let read_message = |index: usize| {
        let offset = MESSAGE_OFFSET + 12 * index;
        [
            word(packet, offset),
            word(packet, offset + 4),
            word(packet, offset + 8),
        ]
    };
    let callback_result = word(packet, 28);
    let mut events = Vec::new();
    let mut replies = Vec::new();
    let eax = if select {
        state.net_select_host_join(
            word(packet, 16),
            |state, instance, template, parent, callback, param| {
                events.push([
                    1,
                    instance,
                    template,
                    parent,
                    callback,
                    param,
                    state.host_mode,
                    state.selected,
                ]);
                for index in 0..count {
                    replies.push(dispatch_message(
                        state,
                        hwnd,
                        read_message(index),
                        callback_result,
                        &mut events,
                    ));
                }
                word(packet, 24)
            },
        )
    } else {
        assert_eq!(count, 1);
        let eax = dispatch_message(
            &mut state,
            hwnd,
            read_message(0),
            callback_result,
            &mut events,
        );
        replies.push(eax);
        eax
    };
    set_words(packet, 0, &[state.instance]);
    write_result(packet, state.host_mode, state.selected, &events, &replies);
    eax
}

fn direct_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for selected in [0, 1, 0x80000000] {
        for message in [0, 1, 2, 0x110, 0x111, 0x112, u32::MAX] {
            for (index, wparam) in [0, 1, 2, 0x3f0, 0x3f1, 0x3f2, 0x3f3, 0xf0f003f1, 0xabcd03f2]
                .into_iter()
                .enumerate()
            {
                let callback_result = [0, 0xdeadbeef][index % 2];
                let input = new_packet(selected, &[[message, wparam, 0xabcdef]], callback_result);
                let mut output = input.clone();
                let (mode, selection, event) = match (message, wparam) {
                    (2, _) => (
                        if selected == 0 { UNSET } else { HOST_MODE },
                        selected,
                        Some([2, HWND, 0, 0, 0, 0, HOST_MODE, selected]),
                    ),
                    (0x110, _) => (
                        HOST_MODE,
                        0,
                        Some([3, HWND, 0, 0, 0, 0, HOST_MODE, selected]),
                    ),
                    (0x111, 0x3f1 | 0xf0f003f1) => (1, 1, Some([2, HWND, 1, 0, 0, 0, 1, 1])),
                    (0x111, 0x3f2 | 0xabcd03f2) => (0, 1, Some([2, HWND, 1, 0, 0, 0, 0, 1])),
                    _ => (HOST_MODE, selected, None),
                };
                write_result(&mut output, mode, selection, event.as_slice(), &[0]);
                cases.push(Case {
                    input,
                    output,
                    eax: 0,
                });
            }
        }
    }
    cases
}

fn select_cases() -> Vec<Case> {
    const INIT: Message = [0x110, 4, INSTANCE];
    const DESTROY: Message = [2, 0, 0];
    const DIALOG: Event = [1, INSTANCE, 104, PARENT, 0x1eb0, INSTANCE, UNSET, SELECTED];
    const FOCUS: Event = [3, HWND, 0, 0, 0, 0, UNSET, SELECTED];
    const DESTROY_UNSET: Event = [2, HWND, 0, 0, 0, 0, UNSET, 0];
    const DESTROY_HOST: Event = [2, HWND, 0, 0, 0, 0, 1, 1];
    const DESTROY_JOIN: Event = [2, HWND, 0, 0, 0, 0, 0, 1];
    const SELECT_HOST: Event = [2, HWND, 1, 0, 0, 0, 1, 1];
    const SELECT_JOIN: Event = [2, HWND, 1, 0, 0, 0, 0, 1];

    let series: [(&[Message], &[Event], u32, u32); 6] = [
        (&[], &[DIALOG], UNSET, SELECTED),
        (&[INIT, DESTROY], &[DIALOG, FOCUS, DESTROY_UNSET], UNSET, 0),
        (
            &[INIT, [0x111, 0x899903f1, 0], DESTROY],
            &[DIALOG, FOCUS, SELECT_HOST, DESTROY_HOST],
            1,
            1,
        ),
        (
            &[INIT, [0x111, 0x800003f2, 0], DESTROY],
            &[DIALOG, FOCUS, SELECT_JOIN, DESTROY_JOIN],
            0,
            1,
        ),
        (
            &[INIT, [0x111, 2, 0], DESTROY],
            &[DIALOG, FOCUS, DESTROY_UNSET],
            UNSET,
            0,
        ),
        (
            &[INIT, [0x111, 0x3f1, 0], [0x111, 0x3f2, 0], DESTROY],
            &[DIALOG, FOCUS, SELECT_HOST, SELECT_JOIN, DESTROY_JOIN],
            0,
            1,
        ),
    ];
    series
        .into_iter()
        .enumerate()
        .map(|(index, (messages, events, eax, selected))| {
            let input = new_packet(SELECTED, messages, [0, 0xdeadbeef][index % 2]);
            let mut output = input.clone();
            write_result(
                &mut output,
                eax,
                selected,
                events,
                &[0; 4][..messages.len()],
            );
            Case { input, output, eax }
        })
        .collect()
}

#[test]
fn getter_returns_full_host_mode_word() {
    for mut input in getter_inputs() {
        let expected = input.clone();
        assert_eq!(run_getter(&mut input), word(&expected, 4));
        assert_eq!(input, expected);
    }
}

#[test]
fn dialog_matches_expected_eax_calls_and_memory() {
    for (entry, cases, select) in [
        (0x1e70, select_cases(), true),
        (0x1eb0, direct_cases(), false),
    ] {
        for (
            index,
            Case {
                mut input,
                output,
                eax,
            },
        ) in cases.into_iter().enumerate()
        {
            assert_eq!(
                run_dialog(&mut input, select),
                eax,
                "RVA {entry:#x}, vector {index}, EAX"
            );
            assert_eq!(input, output, "RVA {entry:#x}, vector {index}, packet");
        }
    }
}

#[test]
#[ignore = "requires the original 32-bit GOG Net.dll"]
fn host_join_matches_net_dll() {
    compare(MODULE, 0x1ea0, 0x10040, &getter_inputs(), run_getter);
    for (entry, cases, select) in [
        (0x1e70, select_cases(), true),
        (0x1eb0, direct_cases(), false),
    ] {
        let inputs: Vec<_> = cases.into_iter().map(|case| case.input).collect();
        compare_abi(MODULE, entry, 0x10044, "netdialog", &inputs, |packet| {
            run_dialog(packet, select)
        });
    }
}

const QUERY_OBJECT_OFFSET: usize = 16;
const QUERY_OBJECT_SIZE: usize = 0x3a44;
const QUERY_TABLE: u32 = 0xe6d8;

// Session mode, local player flag, stored ID, input EAX, returned EAX and output ID.
const QUERY_VECTORS: [(u32, u8, u32, u32, u32, u32); 6] = [
    (0xffffffff, 0, 0, 0x0256e6d8, 0x0256e600, 0),
    (0, 0, 0x12345678, 0xfedcba98, 0xfedcba00, 0),
    (1, 1, 0, 0xdeadbeef, 1, 0),
    (2, 0x80, 0xffffffff, 0, 0xffffff01, 0xffffffff),
    (
        0x80000000, 0xff, 0x12345678, 0xabcd1234, 0x12345601, 0x12345678,
    ),
    (
        0x12345678, 2, 0x800000fe, 0xffffffff, 0x80000001, 0x800000fe,
    ),
];

fn query_packet(mode: u32, flag: u8, id: u32, eax: u32) -> Vec<u8> {
    let mut packet = vec![0xa5; QUERY_OBJECT_OFFSET + QUERY_OBJECT_SIZE + 4];
    set_words(&mut packet, 4, &[eax, 0x5555aaaa]);
    let object = &mut packet[QUERY_OBJECT_OFFSET..];
    set_words(object, 0, &[QUERY_TABLE]);
    set_words(object, 0x3858, &[mode]);
    object[0x3960] = flag;
    set_words(object, 0x3964, &[id]);
    packet
}

fn query_object(packet: &[u8]) -> &[u8; QUERY_OBJECT_SIZE] {
    packet[QUERY_OBJECT_OFFSET..QUERY_OBJECT_OFFSET + QUERY_OBJECT_SIZE]
        .try_into()
        .unwrap()
}

fn run_session_mode(packet: &mut [u8]) -> u32 {
    super::session_mode(query_object(packet))
}

fn run_local_player_id(packet: &mut [u8]) -> u32 {
    let mut output = word(packet, 8);
    let eax = super::local_player_id(query_object(packet), &mut output, word(packet, 4));
    set_words(packet, 8, &[output]);
    eax
}

#[test]
fn session_queries_match_expected_eax_and_memory() {
    for (index, (mode, flag, id, incoming_eax, eax, output)) in
        QUERY_VECTORS.into_iter().enumerate()
    {
        let mut packet = query_packet(mode, flag, id, incoming_eax);
        let mut expected = packet.clone();
        assert_eq!(
            run_session_mode(&mut packet),
            mode,
            "0x4ac0 vector {index}, EAX"
        );
        assert!(packet == expected, "0x4ac0 vector {index}, packet");

        set_words(&mut expected, 8, &[output]);
        assert_eq!(
            run_local_player_id(&mut packet),
            eax,
            "0x6150 vector {index}, EAX"
        );
        assert!(packet == expected, "0x6150 vector {index}, packet");
    }
}

#[test]
#[ignore = "requires the original 32-bit GOG Net.dll"]
fn session_queries_match_net_dll() {
    let inputs: Vec<_> = QUERY_VECTORS
        .into_iter()
        .map(|(mode, flag, id, eax, _, _)| query_packet(mode, flag, id, eax))
        .collect();
    compare_abi(
        MODULE,
        0x4ac0,
        QUERY_TABLE,
        "netquery",
        &inputs,
        run_session_mode,
    );
    compare_abi(
        MODULE,
        0x6150,
        QUERY_TABLE,
        "netquery",
        &inputs,
        run_local_player_id,
    );
}
