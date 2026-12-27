use super::super::*;

const REQUEST: usize = 5 * 4;
const RESPONSE: usize = 27 * 4;

struct Host {
    input: [u32; 5],
    slots: [u32; 3],
    packet: [u32; 2],
    packet_address: Option<usize>,
    events: Vec<[u32; 5]>,
}

impl SceneNotifications for Host {
    fn invalidate(&mut self, scene: u32) -> Result<(), MshError> {
        self.invalidate_eax(scene).map(|_| ())
    }

    fn invalidate_eax(&mut self, scene: u32) -> Result<Option<u32>, MshError> {
        assert_eq!(scene, 0x100);
        self.events.push([0; 5]);
        if self.input[2] & 1 != 0 {
            self.slots[0] = 4;
        }
        Ok(Some(0x8000_1234 ^ self.input[1]))
    }

    fn subscriber(&self, _: u32, slot: SceneSubscriberSlot) -> Option<u32> {
        let index = match slot {
            SceneSubscriberSlot::First => 0,
            SceneSubscriberSlot::Second => 1,
            SceneSubscriberSlot::Third => 2,
        };
        (self.slots[index] != 0).then_some(self.slots[index])
    }

    fn notify(&mut self, id: u32, code: u32, packet: &mut [u32; 2]) -> Result<(), MshError> {
        self.notify_eax(id, code, packet).map(|_| ())
    }

    fn notify_eax(
        &mut self,
        id: u32,
        code: u32,
        packet: &mut [u32; 2],
    ) -> Result<Option<u32>, MshError> {
        assert_eq!(code, 0x15);
        let address = packet.as_ptr() as usize;
        assert_eq!(*self.packet_address.get_or_insert(address), address);
        self.events.push([1, id, code, packet[0], packet[1]]);
        if self.input[2] & 2 != 0 && id == 1 {
            self.slots[1] = 4;
        }
        if self.input[2] & 4 != 0 && id == 2 {
            self.slots[2] = 1;
        }
        if self.input[2] & 8 != 0 {
            packet[0] ^= 0x8000_0001;
            packet[1] = packet[1].wrapping_add(0x1234_5678);
        }
        self.packet = *packet;
        Ok(Some(0x9000_0000 ^ (id * 0x10001) ^ packet[0] ^ packet[1]))
    }
}

fn execute(input: [u32; 5]) -> [u32; 27] {
    let mut host = Host {
        input,
        slots: std::array::from_fn(|i| {
            if input[0] & (1 << i) != 0 {
                i as u32 + 1
            } else {
                0
            }
        }),
        packet: [0; 2],
        packet_address: None,
        events: Vec::new(),
    };
    let eax = scene_notify_1ba0_eax(0x100, input[3], input[1], input[4], &mut host).unwrap();
    let mut output = [0; 27];
    output[0] = eax;
    output[1] = host.events.len() as u32;
    output[2..5].copy_from_slice(&host.slots);
    output[5..7].copy_from_slice(&host.packet);
    for (chunk, event) in output[7..].chunks_exact_mut(5).zip(host.events) {
        chunk.copy_from_slice(&event);
    }
    output
}

#[test]
fn notify_preserves_eax_and_live_slots() {
    // Captured from AniMesh.dll +0x1ba0 with controlled virtual methods.
    let empty = execute([0, 2, 0, 0x1234, 0xdead_beef]);
    assert_eq!(&empty[..7], &[0xdead_beef, 0, 0, 0, 0, 0, 0]);
    let dirty = execute([0, 4, 0, 0x1234, 0xdead_beef]);
    assert_eq!(&dirty[..7], &[0x8000_1230, 1, 0, 0, 0, 0, 0]);
    let live = execute([3, 4, 15, 0x1234, 0xdead_beef]);
    assert_eq!(
        &live[..7],
        &[0x269c_1598, 4, 4, 4, 1, 0x8000_0005, 0x369d_159c]
    );
    assert_eq!(
        &live[7..27],
        &[
            0,
            0,
            0,
            0,
            0,
            1,
            4,
            0x15,
            4,
            0x1234,
            1,
            2,
            0x15,
            0x8000_0005,
            0x1234_68ac,
            1,
            1,
            0x15,
            4,
            0x2468_bf24,
        ]
    );
    let changed = execute([7, 3, 10, 0x1234, 0xdead_beef]);
    assert_eq!(
        &changed[..7],
        &[0x269e_159d, 3, 1, 4, 3, 0x8000_0002, 0x369d_159c]
    );
    assert_eq!(
        &changed[7..22],
        &[
            1,
            1,
            0x15,
            3,
            0x1234,
            1,
            4,
            0x15,
            0x8000_0002,
            0x1234_68ac,
            1,
            3,
            0x15,
            3,
            0x2468_bf24,
        ]
    );
}

#[test]
fn legacy_callback_does_not_invent_eax() {
    struct Legacy;
    impl SceneNotifications for Legacy {
        fn invalidate(&mut self, _: u32) -> Result<(), MshError> {
            Ok(())
        }
        fn subscriber(&self, _: u32, _: SceneSubscriberSlot) -> Option<u32> {
            Some(1)
        }
        fn notify(&mut self, _: u32, _: u32, _: &mut [u32; 2]) -> Result<(), MshError> {
            Ok(())
        }
    }
    let mut legacy = Legacy;
    assert!(scene_notify_1ba0_eax(1, 2, 3, 4, &mut legacy).is_err());
    scene_notify_1ba0(1, 2, 3, &mut legacy).unwrap();
}

#[test]
#[ignore = "requires the GOG AniMesh.dll and x86 notify-EAX oracle"]
fn notify_eax_matches_original() {
    use std::{path::PathBuf, process::Command};
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/animesh_scene_notify_eax.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut cases: Vec<[u32; 5]> = Vec::new();
    for mask in 0..8 {
        for kind in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, u32::MAX] {
            for flags in 0..16 {
                for (source, eax) in [(0, 0), (0x8000_0000, u32::MAX), (0x1234_5678, 0xdead_beef)] {
                    cases.push([mask, kind, flags, source, eax]);
                }
            }
        }
    }
    let inputs: Vec<Vec<u8>> = cases
        .iter()
        .map(|case| {
            let mut bytes: Vec<_> = case.iter().flat_map(|v| v.to_le_bytes()).collect();
            bytes.resize(REQUEST + RESPONSE, 0);
            bytes
        })
        .collect();
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll")).current_dir(root);
    let results = crate::oracle::standalone_results(command, REQUEST, RESPONSE, &inputs);
    assert_eq!(results.len(), cases.len());
    for (case, (status, bytes)) in cases.into_iter().zip(results) {
        assert_eq!(status, 0, "{case:?}");
        let actual: Vec<_> = bytes[REQUEST..]
            .chunks_exact(4)
            .map(|chunk| u32::from_le_bytes(chunk.try_into().unwrap()))
            .collect();
        let expected = execute(case);
        assert_eq!(actual.len(), expected.len());
        if let Some(i) = actual.iter().zip(expected).position(|(a, b)| *a != b) {
            panic!(
                "case {case:?}, word {i}: native {:#x}, Rust {:#x}",
                actual[i], expected[i]
            );
        }
    }
}
