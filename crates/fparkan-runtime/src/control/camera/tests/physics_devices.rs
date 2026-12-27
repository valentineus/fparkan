//! Replay the camera setter on borrowed, loaded physical device tables.

use crate::{
    control::{device_count, device_tag},
    create, load_gameplay_mission, EffectiveControlDevice, EngineServices,
    MissionControlDeviceTableState, MissionControlDeviceTableStatus, MissionMode, MissionRequest,
    MissionStartupInput, ObjectHandle,
};
use fparkan_msh::animesh_scene::query::query_interface_1320;
use fparkan_vfs::DirectoryVfs;
use fparkan_x87::{
    control::{
        camera_motion::{
            camera_motion_update_23ab0,
            physics::{camera_motion_physics_c591, CameraMotionDevices},
            CameraMotion,
        },
        owner_dispatch::query_owner_77f0,
    },
    X87Stack,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

struct Table<'a> {
    columns: HashMap<&'a str, usize>,
    rows: std::str::Lines<'a>,
}

impl<'a> Table<'a> {
    fn new(text: &'a str) -> Self {
        let mut rows = text.lines();
        let columns = rows
            .next()
            .expect("TSV header")
            .trim_start_matches('\u{feff}')
            .split('\t')
            .enumerate()
            .map(|(i, name)| (name, i))
            .collect();
        Self { columns, rows }
    }

    fn field<'r>(&self, row: &'r str, name: &str) -> &'r str {
        row.split('\t')
            .nth(*self.columns.get(name).expect(name))
            .expect(name)
    }
}

fn hex(word: &str) -> u32 {
    u32::from_str_radix(word, 16).expect("hex word")
}

fn words<const N: usize>(text: &str) -> [u32; N] {
    text.split(',')
        .map(hex)
        .collect::<Vec<_>>()
        .try_into()
        .expect("word count")
}

fn trace(variable: &str) -> String {
    let path = std::env::var_os(variable).expect(variable);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"))
}

fn motion(w: [u32; 14]) -> CameraMotion {
    CameraMotion {
        time_origin: w[0],
        power: w[1],
        frequency: w[2],
        transition_seconds: w[3],
        target: w[4..7].try_into().unwrap(),
        offset: w[7..10].try_into().unwrap(),
        previous: w[10..13].try_into().unwrap(),
        transitioning: w[13] as u8,
    }
}

fn motion_words(m: CameraMotion, last: u32) -> [u32; 14] {
    let mut w = [0; 14];
    w[..4].copy_from_slice(&[m.time_origin, m.power, m.frequency, m.transition_seconds]);
    w[4..7].copy_from_slice(&m.target);
    w[7..10].copy_from_slice(&m.offset);
    w[10..13].copy_from_slice(&m.previous);
    w[13] = (last & 0xffff_ff00) | u32::from(m.transitioning);
    w
}

fn owner_devices<'a>(
    table: &'a MissionControlDeviceTableState,
    interface: u32,
    interfaces: &HashMap<u32, ObjectHandle>,
) -> Result<Option<&'a [EffectiveControlDevice]>, &'static str> {
    if interface == 0 {
        return Ok(None);
    }
    if interfaces.get(&interface) != Some(&table.handle) {
        return Err("Control.dll RVA 0xc66e: interface belongs to another owner");
    }
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        return Err("Control.dll RVA 0xc673: unavailable device table");
    };
    Ok(Some(devices))
}

struct CameraReceiver<'a> {
    device: &'a EffectiveControlDevice,
    motion: CameraMotion,
}

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Count,
    Tag(u32),
    Set(u32, [u32; 3]),
}

struct LoadedDevices<'a> {
    devices: &'a [EffectiveControlDevice],
    receiver: CameraReceiver<'a>,
    slot: u32,
    clock: u32,
    events: Vec<Event>,
    setter_status: u16,
    setter_tags: u16,
}

struct LoadedCameraOwner<'a> {
    handle: ObjectHandle,
    cached_velocity: [u32; 3],
    devices: LoadedDevices<'a>,
}

impl CameraMotionDevices for LoadedDevices<'_> {
    fn count(&mut self, _: &mut X87Stack, _: &mut u32) -> u32 {
        self.events.push(Event::Count);
        device_count(self.devices)
    }

    fn tag(&mut self, index: u32, _: &mut X87Stack, _: &mut u32) -> u32 {
        self.events.push(Event::Tag(index));
        device_tag(self.devices, index)
    }

    fn set(&mut self, index: u32, signal: [u32; 3], stack: &mut X87Stack, _: &mut u32) {
        assert_eq!(index, self.slot);
        assert!(std::ptr::eq(
            &self.devices[index as usize],
            self.receiver.device
        ));
        assert_eq!(stack.tags, self.setter_tags, "setter x87 tags");
        assert_eq!(
            stack.status & 0x383f,
            self.setter_status & 0x383f,
            "setter x87 TOP and flags"
        );
        self.events.push(Event::Set(index, signal));
        camera_motion_update_23ab0(&mut self.receiver.motion, stack, self.clock, signal);
    }
}

#[test]
#[ignore = "requires GOG AutoDemo and matching camera physics and setter traces"]
fn loaded_camera_receives_physical_motion_in_reverse_table_order() {
    const SCENE: u32 = 0x1000_0000;
    const CONTROL: u32 = 0x2000_0000;
    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("GOG root");
    let paired_data = trace("FPARKAN_CAMERA_MOTION_REPLAY");
    let physics_data = trace("FPARKAN_CAMERA_PHYSICS_TRACE");
    let paired = Table::new(&paired_data);
    let physics = Table::new(&physics_data);
    let mut physics_by_line = HashMap::new();
    let mut first_devices = HashSet::new();
    let mut first_rows = Vec::new();
    for row in physics.rows.clone() {
        let line: usize = physics.field(row, "line").parse().unwrap();
        assert!(physics_by_line.insert(line, row).is_none());
        if first_devices.insert(hex(physics.field(row, "device"))) {
            first_rows.push(row);
        }
    }

    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
    load_gameplay_mission(
        &mut engine,
        MissionRequest {
            key: "MISSIONS/Autodemo.00/data.tma".into(),
            mode: MissionMode::AutoDemo,
        },
        MissionStartupInput {
            queue_time_ms: 0,
            research_creation_gate: false,
        },
        None,
    )
    .unwrap();
    let mission = engine.loaded.as_ref().unwrap();

    // The first prior X/Y matches the initial TMA placement in carrier-placements.log.
    // Spawned carriers have no initial TMA row in this loaded mission.
    let mut candidates = Vec::new();
    let mut handles = HashSet::new();
    let mut native_owners = HashSet::new();
    let mut excluded = Vec::new();
    for row in first_rows {
        let native_owner = hex(physics.field(row, "owner"));
        let native_device = hex(physics.field(row, "device"));
        assert!(native_owners.insert(native_owner), "duplicate native owner");
        let prior = words::<16>(physics.field(row, "prior"));
        let matches: Vec<_> = mission
            .object_drafts
            .iter()
            .filter(|draft| {
                draft.original_id.is_some()
                    && draft.position[0].to_bits() == prior[3]
                    && draft.position[1].to_bits() == prior[7]
            })
            .collect();
        if matches.is_empty() {
            excluded.push((native_owner, native_device, "no initial TMA placement"));
            continue;
        }
        assert_eq!(
            matches.len(),
            1,
            "ambiguous TMA placement for {native_owner:08x}"
        );
        let id = matches[0].original_id.unwrap();
        let tables: Vec<_> = mission
            .control_device_tables
            .iter()
            .filter(|t| t.original_id == Some(id))
            .collect();
        assert_eq!(tables.len(), 1, "loaded table for {id:?}");
        let table = tables[0];
        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            panic!("unavailable table for {id:?}");
        };
        let slots: Vec<_> = (0..device_count(devices))
            .filter(|&i| device_tag(devices, i) == 4)
            .collect();
        assert!(!slots.is_empty(), "no current tag-4 device for {id:?}");
        if slots.len() != 1 {
            excluded.push((native_owner, native_device, "multiple current tag-4 rows"));
            continue;
        }
        assert!(handles.insert(table.handle), "duplicate loaded handle");
        assert_eq!(
            devices[slots[0] as usize].factory_tag, 4,
            "physical camera factory"
        );
        candidates.push((row, table, slots[0]));
    }
    assert_eq!(native_owners.len(), 6, "native camera owners");
    assert_eq!(candidates.len(), 4, "uniquely placed camera owners");
    assert_eq!(excluded.len(), 2, "unresolved camera owners");
    assert!(excluded
        .iter()
        .all(|&(_, _, reason)| reason == "no initial TMA placement"));
    let mut total_pairs = 0;
    let mut cache_boundaries = 0;
    for &(first, table, slot) in &candidates {
        let native_owner = hex(physics.field(first, "owner"));
        let native_device = hex(physics.field(first, "device"));
        let other = mission
            .control_device_tables
            .iter()
            .find(|t| t.handle != table.handle)
            .unwrap()
            .handle;
        let interfaces = HashMap::from([(CONTROL + 0xc, table.handle), (CONTROL + 0x10c, other)]);
        let mut scene = [0u32; 0x32c / 4];
        scene[0x328 / 4] = CONTROL + 0xc;
        let mut stack = X87Stack::EMPTY;
        let mut interface = 0;
        let status = query_owner_77f0(
            CONTROL,
            SCENE,
            0x204,
            &mut interface,
            &mut stack,
            |receiver, selector, output, _| {
                assert_eq!(receiver, SCENE);
                query_interface_1320(
                    0,
                    selector,
                    output,
                    |offset| scene.get(offset as usize / 4).copied().ok_or("scene slot"),
                    |_, _, _| Err("unexpected outer scene"),
                )
            },
        )
        .unwrap();
        assert_eq!((status, interface), (1, CONTROL + 0xc));
        assert!(owner_devices(table, 0, &interfaces).unwrap().is_none());
        assert!(owner_devices(table, CONTROL + 0x10c, &interfaces).is_err());
        let devices = owner_devices(table, interface, &interfaces)
            .unwrap()
            .unwrap();
        assert_eq!(device_tag(devices, slot), 4, "current descriptor tag");
        assert_eq!(
            devices[slot as usize].factory_tag, 4,
            "physical camera factory after INTO"
        );
        let provider = LoadedDevices {
            devices,
            receiver: CameraReceiver {
                device: &devices[slot as usize],
                motion: motion([0; 14]),
            },
            slot,
            clock: 0,
            events: Vec::new(),
            setter_status: 0,
            setter_tags: 0,
        };
        let mut owner = LoadedCameraOwner {
            handle: table.handle,
            cached_velocity: [0; 3],
            devices: provider,
        };
        assert_eq!(interfaces.get(&interface), Some(&owner.handle));
        let binding = devices[slot as usize]
            .timeline_tracks
            .first()
            .expect("camera track")
            .binding;
        let points = table
            .timeline
            .source(binding)
            .expect("camera binding")
            .points;
        let mut count = 0;
        for row in paired
            .rows
            .clone()
            .filter(|&r| hex(paired.field(r, "device")) == native_device)
        {
            let field = |name: &str| paired.field(row, name);
            assert_eq!(hex(field("owner")), native_owner);
            let line: usize = field("set_line").parse().unwrap();
            let source = *physics_by_line.get(&line).expect("matching physical row");
            let p = |name: &str| physics.field(source, name);
            for name in ["device", "owner", "e4", "f0"] {
                assert_eq!(hex(field(name)), hex(p(name)));
            }
            assert_eq!(points, words::<2>(field("cpt")), "line {line}: CPT binding");
            let before = words::<14>(field("before"));
            let after = words::<14>(field("after"));
            owner.devices.receiver.motion = motion(before);
            owner.devices.clock = hex(field("e4"));
            owner.devices.setter_status = hex(field("set_sw")) as u16;
            owner.devices.setter_tags = hex(field("set_tw")) as u16;
            owner.devices.events.clear();
            owner.cached_velocity = words::<3>(p("cached"));
            let mut stack = X87Stack::EMPTY;
            let mut mxcsr = 0x1f80;
            camera_motion_physics_c591(
                &mut stack,
                &mut mxcsr,
                &words::<16>(p("current")),
                &words::<16>(p("prior")),
                hex(p("f0")),
                &mut owner.cached_velocity,
                Some(&mut owner.devices),
            );
            let signal = words::<3>(field("signal"));
            let mut expected_events = vec![Event::Count];
            for i in (0..device_count(devices)).rev() {
                expected_events.push(Event::Tag(i));
                if i == slot {
                    expected_events.push(Event::Set(i, signal));
                }
            }
            assert_eq!(owner.devices.events, expected_events, "line {line}: calls");
            let actual = motion_words(owner.devices.receiver.motion, before[13]);
            for i in (0..14).filter(|i| !(7..10).contains(i)) {
                assert_eq!(
                    actual[i],
                    after[i],
                    "line {line}: camera +{:#x}",
                    0xa0 + 4 * i
                );
            }
            if !p("next_cached").is_empty() {
                assert_eq!(
                    owner.cached_velocity,
                    words::<3>(p("next_cached")),
                    "line {line}: cache"
                );
                cache_boundaries += 1;
            }
            count += 1;
        }
        assert_eq!(
            count, 6,
            "linked camera observations for {native_owner:08x}"
        );
        total_pairs += count;
        eprintln!(
            "owner {native_owner:08x}, device {native_device:08x}, {:?}, slot {slot}, {count} pairs",
            table.handle
        );
    }
    let excluded_pairs = paired
        .rows
        .clone()
        .filter(|&row| {
            excluded
                .iter()
                .any(|&(_, device, _)| device == hex(paired.field(row, "device")))
        })
        .count();
    for (owner, device, reason) in &excluded {
        eprintln!("excluded owner {owner:08x}, device {device:08x}: {reason}");
    }
    assert_eq!(
        total_pairs + excluded_pairs,
        32,
        "all paired observations accounted for"
    );
    assert_eq!(total_pairs, 24, "replayed pairs");
    assert_eq!(excluded_pairs, 8, "unresolved pairs");
    assert_eq!(cache_boundaries, 20, "observed cache boundaries");
    eprintln!("{} owners, {total_pairs} pairs, {cache_boundaries} observed cache boundaries; {excluded_pairs} excluded pairs", candidates.len());
}
