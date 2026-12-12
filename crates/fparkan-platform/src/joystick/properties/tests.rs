use super::{get_joy_caps, set_joy_range};

// GOG Joystick.dll, SHA-256 f57022573022fc45025bb3e4b62a0888239fd81b982bc3fa6adf17389c9f3b56.
const CAPS: [u32; 3] = [0, u32::MAX, 0x8123_4567];
const SENTINEL: u32 = 0xa5a5_a5a5;
const NEG_100: u32 = (-100_i32) as u32;

// RVA 0x1ad0. Arguments, DirectInput replies, then EAX, global HRESULT and call count.
#[rustfmt::skip]
const RANGES: [([u32; 5], [u32; 2], [u32; 3]); 5] = [
    ([0, 0, 1, NEG_100, 100], [0, 0], [1, 0, 2]),
    ([2, 20, 1, NEG_100, 100], [1, 0], [0, 1, 1]),
    ([3, 4, 1, NEG_100, 100], [0, 0x8000_4005], [0, 0x8000_4005, 2]),
    ([1, 0x8000_0000, u32::MAX, 0x7fff_ffff, 0x8000_0000], [0x8000_0001, 0], [0, 0x8000_0001, 1]),
    ([255, 8, 0, 0, u32::MAX], [0, 1], [0, 1, 2]),
];

fn range_input(args: [u32; 5], replies: [u32; 2]) -> [u32; 25] {
    let mut words = [SENTINEL; 25];
    words[..5].copy_from_slice(&args);
    words[5..7].copy_from_slice(&replies);
    words[7] = 0xdddd_dddd;
    words[8] = 0;
    words
}

fn run_range(words: &mut [u32; 25]) -> u32 {
    let mut devices = [0; 256];
    devices[words[0] as usize] = 0x100 + words[0];
    let mut hr = words[7];
    let eax = set_joy_range(
        &devices,
        &mut hr,
        words[0],
        words[1],
        words[2],
        words[3] as i32,
        words[4] as i32,
        |device, property, payload| {
            let call = words[8] as usize;
            words[8] += 1;
            let start = 9 + call * 8;
            words[start] = device - 0x100;
            words[start + 1] = property;
            words[start + 2..start + 2 + payload.len()].copy_from_slice(payload);
            words[5 + call]
        },
    );
    words[7] = hr;
    eax
}

#[test]
fn range_and_dead_zone_match_captured_properties() {
    for (args, replies, expected) in RANGES {
        let mut words = range_input(args, replies);
        let eax = run_range(&mut words);
        assert_eq!([eax, words[7], words[8]], expected);
        let [index, object, how, min, max] = args;
        assert_eq!(words[9..17], [index, 4, 24, 16, object, how, min, max]);
        if expected[2] == 2 {
            assert_eq!(words[17..], [index, 5, 20, 16, object, how, 500, SENTINEL]);
        } else {
            assert_eq!(words[17..], [SENTINEL; 8]);
        }
    }
}

#[test]
fn caps_returns_the_pointer_bits() {
    for address in CAPS {
        assert_eq!(get_joy_caps(&address), address);
    }
}

#[test]
#[ignore = "requires GOG Joystick.dll and the x86 oracle"]
fn range_matches_original_dll() {
    let inputs: Vec<_> = RANGES
        .map(|(args, replies, _)| {
            range_input(args, replies)
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .collect()
        })
        .into();
    crate::oracle::compare_abi(
        "Joystick.dll",
        0x1ad0,
        0x6360,
        "joyrange",
        &inputs,
        |packet| {
            let mut words = std::array::from_fn(|i| {
                u32::from_le_bytes(packet[i * 4..i * 4 + 4].try_into().unwrap())
            });
            let eax = run_range(&mut words);
            for (out, value) in packet.as_chunks_mut::<4>().0.iter_mut().zip(words) {
                out.copy_from_slice(&value.to_le_bytes());
            }
            eax
        },
    );
}

#[test]
#[ignore = "requires GOG Joystick.dll"]
fn caps_matches_original_dll() {
    let inputs = CAPS.map(|address| address.to_le_bytes().to_vec());
    crate::oracle::compare("Joystick.dll", 0x1b80, 0x6384, &inputs, |memory| {
        get_joy_caps(&u32::from_le_bytes(memory.try_into().unwrap()))
    });
}
