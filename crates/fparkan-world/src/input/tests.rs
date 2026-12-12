use super::InputSnapshot;
use crate::oracle::{compare, compare_abi};

const MODULE: &str = "World3D.dll";

// World3D.dll (GOG), SHA-256 17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e.
// Key vectors contain the index, the byte at that index, and EAX.
const KEYS: [(u32, u8, u32); 9] = [
    (0, 0, 0),
    (1, 1, 1),
    (255, 2, 0),
    (256, 1, 0x101),
    (510, 128, 0x100),
    (515, 1, 0x201),
    (516, 255, 0x200),
    (699, 1, 0x201),
    (699, 0, 0x200),
];
const WORDS: [u32; 4] = [0, 1, u32::MAX, 0x1234_5678];
const MOUSE_SHIFTS: [([i32; 3], u32); 3] = [
    ([0; 3], 0),
    ([i32::MIN, -1, i32::MAX], u32::MAX),
    ([1, 0x1234_5678, 0xdead_beef_u32 as i32], 0x1234_5678),
];

#[test]
fn key_pressed_matches_saved_vectors() {
    for (index, byte, expected) in KEYS {
        let mut snapshot = InputSnapshot {
            keys: [0; 700],
            ..InputSnapshot::default()
        };
        snapshot.keys[index as usize] = byte;
        assert_eq!(snapshot.std_is_key_pressed(index), expected, "key {index}");
    }
}

#[test]
fn keyboard_lock_matches_saved_vectors() {
    for keyboard_enabled in WORDS {
        let input = InputSnapshot {
            keyboard_enabled,
            active: 0x8765_4321,
            mouse_shift: [1, -2, 3],
            keys: [1; 700],
            manual_events: vec![[1, 2, 3]],
            mouse_state: 0x1234,
            joystick: 0x5678,
        };
        let mut locked = input.clone();
        locked.std_lock_keyboard();
        let mut expected = input.clone();
        expected.keyboard_enabled = 0;
        assert_eq!(locked, expected, "lock from {keyboard_enabled:#x}");

        let mut unlocked = input;
        unlocked.std_unlock_keyboard();
        expected.keyboard_enabled = 1;
        assert_eq!(unlocked, expected, "unlock from {keyboard_enabled:#x}");
    }
}

#[test]
fn application_active_matches_saved_vectors() {
    for active in WORDS {
        let snapshot = InputSnapshot {
            active,
            ..InputSnapshot::default()
        };
        assert_eq!(snapshot.std_is_application_active(), active);
    }
}

#[test]
fn mouse_shift_matches_saved_vectors() {
    for (mouse_shift, expected_eax) in MOUSE_SHIFTS {
        let snapshot = InputSnapshot {
            mouse_shift,
            ..InputSnapshot::default()
        };
        let [mut x, mut y, mut z] = [i32::from_le_bytes([0xaa; 4]); 3];
        let eax = snapshot.std_get_mouse_shift(&mut x, &mut y, &mut z);
        assert_eq!(eax, expected_eax, "shift {mouse_shift:?}: EAX");
        assert_eq!([x, y, z], mouse_shift);
    }
}

#[test]
#[ignore = "requires GOG World3D.dll and the x86 oracle"]
fn input_matches_original_dll() {
    let keys: Vec<_> = KEYS
        .iter()
        .map(|&(index, byte, _)| {
            let mut packet = vec![0; 700];
            packet[index as usize] = byte;
            packet.extend_from_slice(&index.to_le_bytes());
            packet
        })
        .collect();
    compare_abi(MODULE, 0x145a0, 0x2a490, "worldinput", &keys, |packet| {
        let (keys, index) = packet.split_at(700);
        let snapshot = InputSnapshot {
            keys: keys.try_into().unwrap(),
            ..InputSnapshot::default()
        };
        let index = u32::from_le_bytes(index.try_into().unwrap());
        let eax = snapshot.std_is_key_pressed(index);
        packet[..700].copy_from_slice(&snapshot.keys);
        eax
    });

    let words = WORDS.map(|word| word.to_le_bytes().to_vec());
    for (rva, update) in [
        (
            0x145c0,
            InputSnapshot::std_lock_keyboard as fn(&mut InputSnapshot),
        ),
        (0x145d0, InputSnapshot::std_unlock_keyboard),
    ] {
        compare_abi(MODULE, rva, 0x234fc, "worldinput", &words, |packet| {
            let mut snapshot = InputSnapshot {
                keyboard_enabled: u32::from_le_bytes(packet.try_into().unwrap()),
                ..InputSnapshot::default()
            };
            update(&mut snapshot);
            packet.copy_from_slice(&snapshot.keyboard_enabled.to_le_bytes());
            0
        });
    }
    compare(MODULE, 0x14720, 0x23500, &words, |packet| {
        let snapshot = InputSnapshot {
            active: u32::from_le_bytes(packet.try_into().unwrap()),
            ..InputSnapshot::default()
        };
        let eax = snapshot.std_is_application_active();
        packet.copy_from_slice(&snapshot.active.to_le_bytes());
        eax
    });

    let shifts = MOUSE_SHIFTS.map(|(shift, _)| {
        let mut packet = Vec::with_capacity(24);
        for offset in shift {
            packet.extend_from_slice(&offset.to_le_bytes());
        }
        packet.extend_from_slice(&[0xaa; 12]);
        packet
    });
    compare_abi(MODULE, 0x14760, 0x7951d4, "worldinput", &shifts, |packet| {
        let words = [0, 4, 8, 12, 16, 20]
            .map(|offset| i32::from_le_bytes(packet[offset..offset + 4].try_into().unwrap()));
        let [sx, sy, sz, mut x, mut y, mut z] = words;
        let snapshot = InputSnapshot {
            mouse_shift: [sx, sy, sz],
            ..InputSnapshot::default()
        };
        let eax = snapshot.std_get_mouse_shift(&mut x, &mut y, &mut z);
        let words = snapshot.mouse_shift.into_iter().chain([x, y, z]);
        for (bytes, word) in packet.chunks_exact_mut(4).zip(words) {
            bytes.copy_from_slice(&word.to_le_bytes());
        }
        eax
    });
}
