use super::Joystick;

// GOG Joystick.dll, SHA-256 f57022573022fc45025bb3e4b62a0888239fd81b982bc3fa6adf17389c9f3b56.
// PeekJoyMessage, RVA 0x1b90. Unlisted state bytes are zero.
type State = &'static [(usize, u32)];

struct Device {
    present: bool,
    controls: [u32; 3],
    sample: State,
    current: State,
    previous: State,
    copy_bytes: u32,
    results: [u32; 4],
}

const DEVICE: Device = Device {
    present: true,
    controls: [0; 3],
    sample: &[],
    current: &[],
    previous: &[],
    copy_bytes: 80,
    results: [0; 4],
};

struct Case {
    name: &'static str,
    table: bool,
    devices: &'static [Device],
    states: &'static [(State, State)],
    calls: &'static [[u32; 4]],
    messages: &'static [[u32; 4]],
}

const BUTTONS: State = &[(48, 0x80), (49, 1), (50, 0x80)];
const AXES: State = &[(0, 1), (4, 0xffff_fffe), (8, 3), (12, 4), (16, 5), (20, 6)];
const HATS: State = &[(32, u32::MAX), (36, 9000), (44, 27000)];
#[rustfmt::skip]
const OVERLAP: State = &[
    (0, 1), (4, 2), (8, 3), (12, 4), (16, 5), (20, 6), (24, 7), (28, 8),
    (32, 9), (36, 10), (40, 11), (44, 12), (48, 0x80), (79, 1),
];
const PARTIAL: State = &[(0, 0xaabb_ff00), (12, 123), (32, u32::MAX), (48, 0x80)];
const UNCHANGED: State = &[(0, 1), (32, 5), (48, 0x80)];
const THREE_LAST: State = &[(12, 0xffff_ff9c), (32, 18000), (49, 1)];
const LOW_BYTES: State = &[(0, 4), (32, 0xffff), (36, 1), (48, 2), (49, 1), (50, 3)];

const FIRST_CALLS: [[u32; 4]; 4] = [
    [0, 0x1c, 0, 0],
    [0, 0x64, 0, 0],
    [0, 0x24, 80, 0],
    [0, 0x20, 0, 0],
];

const CASES: &[Case] = &[
    Case {
        name: "empty",
        table: false,
        devices: &[],
        states: &[],
        calls: &[],
        messages: &[],
    },
    Case {
        name: "null_table",
        table: false,
        devices: &[DEVICE, DEVICE],
        states: &[(&[], &[]), (&[], &[])],
        calls: &[],
        messages: &[],
    },
    Case {
        name: "missing",
        table: true,
        devices: &[Device {
            present: false,
            ..DEVICE
        }],
        states: &[(&[], &[])],
        calls: &[],
        messages: &[],
    },
    Case {
        name: "no_controls",
        table: true,
        devices: &[Device {
            sample: &[(0, 1), (48, 0x80)],
            ..DEVICE
        }],
        states: &[(&[(0, 1), (48, 0x80)], &[])],
        calls: &FIRST_CALLS,
        messages: &[],
    },
    Case {
        name: "buttons",
        table: true,
        devices: &[Device {
            controls: [0, 4, 0],
            sample: BUTTONS,
            previous: &[(49, 0x80), (50, 0x80), (51, 1)],
            ..DEVICE
        }],
        states: &[(BUTTONS, BUTTONS)],
        calls: &FIRST_CALLS,
        messages: &[[0, 0x464, 0, 0], [0, 0x465, 0, 0], [0, 0x487, 0, 0]],
    },
    Case {
        name: "axes",
        table: true,
        devices: &[Device {
            controls: [3, 0, 0],
            sample: AXES,
            previous: &[(4, 0xffff_fffe), (20, 6)],
            ..DEVICE
        }],
        states: &[(AXES, AXES)],
        calls: &FIRST_CALLS,
        messages: &[
            [0, 0x4a8, 0, 1],
            [0, 0x4ab, 0, 4],
            [0, 0x4ac, 0, 5],
            [0, 0x4aa, 0, 3],
        ],
    },
    Case {
        name: "hats",
        table: true,
        devices: &[Device {
            controls: [0, 0, 4],
            sample: HATS,
            previous: &[(36, 9000), (40, 0xffff)],
            ..DEVICE
        }],
        states: &[(HATS, HATS)],
        calls: &FIRST_CALLS,
        messages: &[
            [0, 0x4a4, 0, u32::MAX],
            [0, 0x4a6, 0, 0],
            [0, 0x4a7, 0, 27000],
        ],
    },
    Case {
        name: "overlap",
        table: true,
        devices: &[Device {
            controls: [8, 32, 4],
            sample: OVERLAP,
            previous: &[(52, 1)],
            ..DEVICE
        }],
        states: &[(OVERLAP, OVERLAP)],
        calls: &FIRST_CALLS,
        messages: &[
            [0, 0x464, 0, 0],
            [0, 0x488, 0, 0],
            [0, 0x483, 0, 0],
            [0, 0x4a8, 0, 1],
            [0, 0x4ab, 0, 4],
            [0, 0x4a9, 0, 2],
            [0, 0x4ac, 0, 5],
            [0, 0x4aa, 0, 3],
            [0, 0x4ad, 0, 6],
            [0, 0x4ae, 0, 7],
            [0, 0x4af, 0, 8],
            [0, 0x4b0, 0, 9],
            [0, 0x4b1, 0, 10],
            [0, 0x4b2, 0, 11],
            [0, 0x4a7, 0, 12],
        ],
    },
    Case {
        name: "partial",
        table: true,
        devices: &[Device {
            controls: [1, 1, 1],
            sample: &[(0, 0xff00), (12, 1), (32, 543), (48, 1)],
            current: &[(0, 0xaabb_ccdd), (12, 123), (32, u32::MAX), (48, 0x80)],
            copy_bytes: 2,
            results: [0x8000_0001, 1, 0x8000_4005, u32::MAX],
            ..DEVICE
        }],
        states: &[(PARTIAL, PARTIAL)],
        calls: &FIRST_CALLS,
        messages: &[
            [0, 0x464, 0, 0],
            [0, 0x4a8, 0, 0xaabb_ff00],
            [0, 0x4ab, 0, 123],
            [0, 0x4a4, 0, u32::MAX],
        ],
    },
    Case {
        name: "unchanged",
        table: true,
        devices: &[Device {
            controls: [2, 2, 1],
            current: UNCHANGED,
            previous: UNCHANGED,
            copy_bytes: 0,
            results: [1, 2, 3, 4],
            ..DEVICE
        }],
        states: &[(UNCHANGED, UNCHANGED)],
        calls: &FIRST_CALLS,
        messages: &[],
    },
    Case {
        name: "three",
        table: true,
        devices: &[
            Device {
                controls: [1, 0, 0],
                sample: &[(0, 42)],
                ..DEVICE
            },
            Device {
                present: false,
                ..DEVICE
            },
            Device {
                controls: [1, 2, 1],
                sample: THREE_LAST,
                previous: &[(0, 1)],
                ..DEVICE
            },
        ],
        states: &[
            (&[(0, 42)], &[(0, 42)]),
            (&[], &[]),
            (THREE_LAST, THREE_LAST),
        ],
        calls: &[
            FIRST_CALLS[0],
            FIRST_CALLS[1],
            FIRST_CALLS[2],
            FIRST_CALLS[3],
            [2, 0x1c, 0, 0],
            [2, 0x64, 0, 0],
            [2, 0x24, 80, 160],
            [2, 0x20, 0, 0],
        ],
        messages: &[
            [0, 0x4a8, 0, 42],
            [0, 0x465, 2, 0],
            [0, 0x4a8, 2, 0],
            [0, 0x4ab, 2, 0xffff_ff9c],
            [0, 0x4a4, 2, 18000],
        ],
    },
    Case {
        name: "low_bytes",
        table: true,
        devices: &[Device {
            controls: [0x100, 0x102, 0xff00_0001],
            sample: LOW_BYTES,
            ..DEVICE
        }],
        states: &[(LOW_BYTES, &[(32, 0xffff), (48, 2), (49, 1)])],
        calls: &FIRST_CALLS,
        messages: &[[0, 0x464, 0, 0], [0, 0x465, 0, 0], [0, 0x4a4, 0, 0xffff]],
    },
];

const GUARD: u8 = 0xa5;

fn state_bytes(state: State) -> [u8; 80] {
    let mut bytes = [0; 80];
    for &(offset, value) in state {
        if offset < 48 {
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        } else {
            bytes[offset] = u8::try_from(value).unwrap();
        }
    }
    bytes
}

fn append_words(bytes: &mut Vec<u8>, words: &[u32]) {
    bytes.extend(words.iter().flat_map(|word| word.to_le_bytes()));
}

fn read_words<const N: usize>(bytes: &[u8]) -> [u32; N] {
    assert_eq!(bytes.len(), N * 4);
    std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()))
}

fn write_words(bytes: &mut [u8], words: &[u32]) {
    assert_eq!(bytes.len(), words.len() * 4);
    for (dest, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        dest.copy_from_slice(&word.to_le_bytes());
    }
}

fn input_packet(case: &Case) -> Vec<u8> {
    let n = case.devices.len();
    let mut bytes = Vec::with_capacity(16 + 1828 * n);
    append_words(
        &mut bytes,
        &[n as u32, u32::from(case.table), 0xdddd_dddd, 0],
    );
    for device in case.devices {
        append_words(&mut bytes, &[u32::from(device.present)]);
    }
    for device in case.devices {
        let [axes, buttons, povs] = device.controls;
        append_words(&mut bytes, &[44, 0, 0, axes, buttons, povs, 0, 0, 0, 0, 0]);
    }
    for device in case.devices {
        bytes.extend(state_bytes(device.sample));
    }
    for device in case.devices {
        append_words(&mut bytes, &[device.copy_bytes]);
        append_words(&mut bytes, &device.results);
    }
    for device in case.devices {
        bytes.extend(state_bytes(device.current));
    }
    for device in case.devices {
        bytes.extend(state_bytes(device.previous));
    }
    bytes.resize(bytes.len() + 1520 * n, GUARD);
    assert_eq!(bytes.len(), 16 + 1828 * n);
    bytes
}

fn expected_packet(case: &Case, input: &[u8]) -> Vec<u8> {
    let n = case.devices.len();
    assert_eq!(case.states.len(), n);
    let mut bytes = input[..16 + 148 * n].to_vec();
    write_words(
        &mut bytes[8..16],
        &[case.messages.len() as u32, case.calls.len() as u32],
    );
    for &(current, _) in case.states {
        bytes.extend(state_bytes(current));
    }
    for &(_, previous) in case.states {
        bytes.extend(state_bytes(previous));
    }
    for call in case.calls {
        append_words(&mut bytes, call);
    }
    bytes.resize(16 + 372 * n, GUARD);
    for message in case.messages {
        append_words(&mut bytes, message);
        bytes.extend([GUARD; 12]);
    }
    bytes.resize(input.len(), GUARD);
    bytes
}

fn run_peek(packet: &mut [u8]) -> u32 {
    let (header, packet) = packet.split_at_mut(16);
    let [device_count, table, mut message_count, _] = read_words(header);
    let mut call_count = 0u32;
    let count = u8::try_from(device_count).unwrap();
    let n = usize::from(count);
    let (present, packet) = packet.split_at_mut(4 * n);
    let (caps, packet) = packet.split_at_mut(44 * n);
    let (samples, packet) = packet.split_at_mut(80 * n);
    let (replies, packet) = packet.split_at_mut(20 * n);
    let (current, packet) = packet.split_at_mut(80 * n);
    let (previous, packet) = packet.split_at_mut(80 * n);
    let (calls, message_bytes) = packet.split_at_mut(64 * n);

    let devices: Vec<_> = present
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .map(|(i, bytes)| {
            if read_words::<1>(bytes)[0] == 0 {
                0
            } else {
                i as u32 + 1
            }
        })
        .collect();
    let caps: Vec<_> = caps
        .as_chunks::<44>()
        .0
        .iter()
        .map(|b| read_words::<11>(b))
        .collect();
    let replies: Vec<_> = replies
        .as_chunks::<20>()
        .0
        .iter()
        .map(|b| read_words::<5>(b))
        .collect();
    let mut messages: Vec<_> = message_bytes
        .as_chunks::<28>()
        .0
        .iter()
        .map(|b| read_words::<7>(b))
        .collect();
    let current_address = current.as_ptr() as usize;
    let mut joystick = Joystick {
        count,
        devices: (table != 0).then_some(devices.as_slice()),
        caps: &caps,
        current,
        previous,
    };
    let eax = joystick.peek_joy_message(&mut messages, &mut message_count, |device, slot, out| {
        let i = (device - 1) as usize;
        let [copy, acquire, poll, state, unacquire] = replies[i];
        let (offset, result) = match slot {
            0x1c => (0, acquire),
            0x64 => (0, poll),
            0x24 => {
                let address = out.as_ptr() as usize;
                let offset = address.checked_sub(current_address).unwrap();
                let copy = copy as usize;
                out[..copy].copy_from_slice(&samples[80 * i..80 * i + copy]);
                (u32::try_from(offset).unwrap(), state)
            }
            0x20 => (0, unacquire),
            _ => panic!("unexpected DirectInput vtable offset {slot:#x}"),
        };
        let start = call_count as usize * 16;
        write_words(
            &mut calls[start..start + 16],
            &[i as u32, slot, out.len() as u32, offset],
        );
        call_count += 1;
        result
    });

    write_words(&mut header[8..16], &[message_count, call_count]);
    for (dest, words) in message_bytes
        .as_chunks_mut::<28>()
        .0
        .iter_mut()
        .zip(messages)
    {
        write_words(dest, &words);
    }
    eax
}

#[test]
fn peek_matches_captured_messages_and_state() {
    for case in CASES {
        let mut packet = input_packet(case);
        let expected = expected_packet(case, &packet);
        assert_eq!(run_peek(&mut packet), 0, "{} EAX", case.name);
        for (offset, (&actual, &expected)) in packet.iter().zip(&expected).enumerate() {
            assert_eq!(actual, expected, "{} packet byte {offset:#x}", case.name);
        }
    }
}

#[test]
#[ignore = "requires GOG Joystick.dll and the x86 oracle"]
fn peek_matches_original_dll() {
    let inputs: Vec<_> = CASES.iter().map(input_packet).collect();
    crate::oracle::compare_abi("Joystick.dll", 0x1b90, 0x6360, "joypeek", &inputs, run_peek);
}
