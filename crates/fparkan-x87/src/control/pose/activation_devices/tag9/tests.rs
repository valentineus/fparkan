use super::*;
use crate::{oracle, property, X87Stack};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const DEVICE: usize = 0x11c;
const REQUEST: usize = 8 + DEVICE + 24 + 108;
const RESPONSE: usize = 4 + DEVICE + 12 * 24 + 4 + 108;
type Event = [u32; 6];

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, values: &[u32]) {
    for (i, value) in values.iter().enumerate() {
        bytes[at + 4 * i..at + 4 * i + 4].copy_from_slice(&value.to_le_bytes());
    }
}

fn put_stack(bytes: &mut [u8], at: usize, stack: &X87Stack) {
    bytes[at..at + 108].fill(0);
    bytes[at..at + 2].copy_from_slice(&0x007f_u16.to_le_bytes());
    bytes[at + 4..at + 6].copy_from_slice(&stack.status.to_le_bytes());
    bytes[at + 8..at + 10].copy_from_slice(&stack.tags.to_le_bytes());
    bytes[at + 28..at + 108].copy_from_slice(stack.st.as_flattened());
}

#[derive(Clone, Debug)]
struct Scenario {
    owner: bool,
    manager: u32,
    cached: u32,
    name_mask: u8,
    ids: [u32; 3],
    resources: [u32; 3],
    handlers: [u32; 3],
    pattern: u8,
    occupied: bool,
}

fn packet(s: &Scenario) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    put(&mut bytes, 0, &[u32::from(s.owner), s.manager]);
    let device = &mut bytes[8..8 + DEVICE];
    for (i, byte) in device.iter_mut().enumerate() {
        *byte = s.pattern.wrapping_add((i as u8).wrapping_mul(37));
    }
    put(device, 0x94, &[s.cached]);
    put(device, 0xcc, &s.ids);
    for (index, offset) in [0xdc, 0xfc].into_iter().enumerate() {
        if s.name_mask & (1 << index) == 0 {
            device[offset] = 0;
        } else {
            device[offset] |= 1;
        }
    }
    put(&mut bytes, 8 + DEVICE, &s.resources);
    put(&mut bytes, 8 + DEVICE + 12, &s.handlers);
    let mut stack = X87Stack::EMPTY;
    if s.occupied {
        stack.status = 0x3820;
        stack.tags = 0x3fff;
        stack.st[0][7..].copy_from_slice(&[0x80, 0xff, 0x3f]);
    }
    put_stack(&mut bytes, 8 + DEVICE + 24, &stack);
    bytes
}

struct Host {
    resources: [u32; 3],
    handlers: [u32; 3],
    names: [[u8; 32]; 2],
    lookups: usize,
    scenes: usize,
    events: Vec<Event>,
    fail_at: Option<usize>,
}

impl Host {
    fn event(&mut self, event: Event) -> Result<(), usize> {
        let index = self.events.len();
        self.events.push(event);
        if self.fail_at == Some(index) {
            Err(index)
        } else {
            Ok(())
        }
    }
}

impl Tag9EffectsHost for Host {
    type Manager = u32;
    type Resource = u32;
    type SceneHandler = u32;
    type Error = usize;

    fn delete_effect(&mut self, manager: u32, id: u32) -> Result<(), usize> {
        self.event([1, manager, id, 0, 0, 0])
    }

    fn find_effect(
        &mut self,
        manager: u32,
        first: &[u8; 32],
        second: &[u8; 32],
    ) -> Result<u32, usize> {
        assert_eq!([*first, *second], self.names);
        let resource = self.resources[self.lookups];
        self.lookups += 1;
        self.event([2, manager, 0xdc, 0xfc, resource, 0])?;
        Ok(resource)
    }

    fn scene_handler(&mut self) -> Result<u32, usize> {
        let handler = self.handlers[self.scenes];
        self.scenes += 1;
        self.event([3, 0, handler, 0, 0, 0])?;
        Ok(handler)
    }

    fn create_effect(
        &mut self,
        manager: u32,
        resource: u32,
        context: Tag9EffectContext<u32>,
        id: u32,
    ) -> Result<(), usize> {
        self.event([
            4,
            manager,
            resource,
            context.scene_handler,
            context.reserved,
            id,
        ])
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    let input = &bytes[8..8 + DEVICE];
    let cached = word(input, 0x94);
    let names = [
        input[0xdc..0xfc].try_into().unwrap(),
        input[0xfc..0x11c].try_into().unwrap(),
    ];
    let mut device = Tag9EffectAttachment {
        manager: (cached != 0).then_some(cached),
        names,
        instance_ids: std::array::from_fn(|i| word(input, 0xcc + i * 4)),
    };
    let owner_manager = word(bytes, 4);
    let owner = (word(bytes, 0) != 0).then_some((owner_manager != 0).then_some(owner_manager));
    let mut host = Host {
        resources: std::array::from_fn(|i| word(bytes, 8 + DEVICE + i * 4)),
        handlers: std::array::from_fn(|i| word(bytes, 8 + DEVICE + 12 + i * 4)),
        names,
        lookups: 0,
        scenes: 0,
        events: Vec::new(),
        fail_at: None,
    };
    bind_tag9_effects_254e0(&mut device, owner, &mut host).unwrap();
    let input = bytes[8..8 + DEVICE].to_vec();
    let out = &mut bytes[REQUEST + 4..];
    out[..DEVICE].copy_from_slice(&input);
    put(out, 0x94, &[device.manager.unwrap_or(0)]);
    put(out, 0xcc, &device.instance_ids);
    for (i, event) in host.events.iter().enumerate() {
        put(out, DEVICE + i * 24, event);
    }
    put(out, DEVICE + 12 * 24, &[host.events.len() as u32]);
    let fp_in = &bytes[8 + DEVICE + 24..REQUEST].to_vec();
    let fp_out = &mut bytes[REQUEST + 4 + DEVICE + 12 * 24 + 4..];
    fp_out.copy_from_slice(fp_in);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_ACTIVATION_DEVICES_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-pose-activation/control-activation-devices.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll")).arg("effects");
    let mut results = oracle::standalone_results(command, REQUEST, RESPONSE, inputs);
    for (_, packet) in &mut results {
        let at = REQUEST + 4 + DEVICE + 12 * 24 + 4;
        // Native FNSAVE includes host addresses and reserved bytes. Compare
        // the control, status, tags and all eight raw register payloads.
        packet[at + 2..at + 4].fill(0);
        packet[at + 6..at + 8].fill(0);
        packet[at + 10..at + 28].fill(0);
    }
    results
}

fn sample() -> Scenario {
    Scenario {
        owner: true,
        manager: 2,
        cached: 1,
        name_mask: 3,
        ids: [u32::MAX, 9, u32::MAX - 1],
        resources: [0, 0xabc, u32::MAX],
        handlers: [0, 0x123, u32::MAX],
        pattern: 0x6a,
        occupied: true,
    }
}

fn sample_host(fail_at: Option<usize>) -> (Tag9EffectAttachment<u32>, Host) {
    let s = sample();
    let bytes = packet(&s);
    let input = &bytes[8..8 + DEVICE];
    let names = [
        input[0xdc..0xfc].try_into().unwrap(),
        input[0xfc..0x11c].try_into().unwrap(),
    ];
    (
        Tag9EffectAttachment {
            manager: Some(1),
            names,
            instance_ids: s.ids,
        },
        Host {
            resources: s.resources,
            handlers: s.handlers,
            names,
            lookups: 0,
            scenes: 0,
            events: Vec::new(),
            fail_at,
        },
    )
}

#[test]
fn effects_follow_native_call_order_and_id_wrap() {
    let (mut device, mut host) = sample_host(None);
    bind_tag9_effects_254e0(&mut device, Some(Some(2)), &mut host).unwrap();
    assert_eq!(device.manager, Some(2));
    assert_eq!(device.instance_ids, [0x2000_0001, 10, u32::MAX]);
    assert_eq!(
        host.events,
        [
            [2, 2, 0xdc, 0xfc, 0, 0],
            [3, 0, 0, 0, 0, 0],
            [4, 2, 0, 0, 0, 0x2000_0001],
            [1, 2, 9, 0, 0, 0],
            [2, 2, 0xdc, 0xfc, 0xabc, 0],
            [3, 0, 0x123, 0, 0, 0],
            [4, 2, 0xabc, 0x123, 0, 10],
            [1, 2, u32::MAX - 1, 0, 0, 0],
            [2, 2, 0xdc, 0xfc, u32::MAX, 0],
            [3, 0, u32::MAX, 0, 0, 0],
            [4, 2, u32::MAX, u32::MAX, 0, u32::MAX],
        ]
    );
}

#[test]
fn missing_owner_manager_and_names_leave_ids_untouched() {
    for (owner, mask, expected_manager) in [
        (None, 3, Some(1)),
        (Some(None), 3, None),
        (Some(Some(2)), 0, Some(2)),
        (Some(Some(2)), 1, Some(2)),
        (Some(Some(2)), 2, Some(2)),
    ] {
        let (mut device, mut host) = sample_host(None);
        if mask & 1 == 0 {
            device.names[0][0] = 0;
        }
        if mask & 2 == 0 {
            device.names[1][0] = 0;
        }
        let ids = device.instance_ids;
        bind_tag9_effects_254e0(&mut device, owner, &mut host).unwrap();
        assert_eq!(device.manager, expected_manager);
        assert_eq!(device.instance_ids, ids);
        assert!(host.events.is_empty());
    }
}

#[test]
fn failures_preserve_prior_effects_and_id_stores() {
    // Every row has an existing ID, so each iteration has four calls.
    for failure in 0..12 {
        let (mut device, mut host) = sample_host(Some(failure));
        device.instance_ids = [5, 6, 7];
        assert_eq!(
            bind_tag9_effects_254e0(&mut device, Some(Some(2)), &mut host),
            Err(failure)
        );
        assert_eq!(host.events.len(), failure + 1);
        let expected = std::array::from_fn(|i| {
            let initial = 5 + i as u32;
            if failure >= i * 4 + 2 {
                initial + 1
            } else {
                initial
            }
        });
        assert_eq!(device.instance_ids, expected);
        assert_eq!(device.manager, Some(2));
    }
}

#[test]
#[ignore = "requires the 32-bit activation devices oracle and GOG DLLs"]
fn effects_boundaries_match_original() {
    let mut inputs = Vec::new();
    for owner in [false, true] {
        for manager in 0..=2 {
            for name_mask in 0..=3 {
                let s = Scenario {
                    owner,
                    manager,
                    name_mask,
                    ..sample()
                };
                inputs.push(packet(&s));
            }
        }
    }
    for (input, (status, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), status);
        assert_eq!(actual, expected);
    }
}

#[test]
#[ignore = "requires the 32-bit activation devices oracle and GOG DLLs"]
fn generated_effects_match_original() {
    let id = prop_oneof![
        3 => Just(u32::MAX),
        2 => Just(u32::MAX - 1),
        2 => Just(0),
        3 => any::<u32>(),
    ];
    let strategy = (
        any::<bool>(),
        0_u32..=2,
        0_u32..=2,
        0_u8..=3,
        proptest::array::uniform3(id),
        proptest::array::uniform3(any::<u32>()),
        proptest::array::uniform3(any::<u32>()),
        any::<u8>(),
        any::<bool>(),
    );
    for seed in [property::seed(0x254e0), property::seed(0x254e1)] {
        property::compare(
            "Control.dll RVA 0x254e0",
            seed,
            256,
            strategy.clone(),
            |(owner, manager, cached, name_mask, ids, resources, handlers, pattern, occupied)| {
                packet(&Scenario {
                    owner,
                    manager,
                    cached,
                    name_mask,
                    ids,
                    resources,
                    handlers,
                    pattern,
                    occupied,
                })
            },
            original,
            run,
        );
    }
}
