use super::{
    apply_manual_weapon_action, ManualWeaponAction, ManualWeaponError, ManualWeaponHost,
    ManualWeaponRowState,
};
use crate::oracle;
use std::path::PathBuf;
use std::process::Command as ProcessCommand;

const MAX_ROWS: usize = 8;
const MAX_COMMANDS: usize = 6;
const MAX_EVENTS: usize = 40;
const ROW_OFFSET: usize = 0x58;
const ROW_BYTES: usize = MAX_ROWS * 4;
const MANAGER_BYTES: usize = ROW_OFFSET + ROW_BYTES + 16;
const REQUEST_BYTES: usize = 4 + MAX_ROWS * 4 + MANAGER_BYTES + 12 + MAX_COMMANDS * 20;
const EVENT_BYTES: usize = 20 + ROW_BYTES;
const OUTPUT_BYTES: usize = MANAGER_BYTES + 8 + MAX_EVENTS * EVENT_BYTES;
const REPLY_BYTES: usize = MAX_COMMANDS * OUTPUT_BYTES;

#[derive(Clone, Copy, Debug)]
struct Action {
    kind: ManualWeaponAction,
    ordinal: i32,
    repeat: u32,
    active: u32,
}

#[derive(Clone)]
struct Scenario {
    pattern: u32,
    tags: Vec<u32>,
    rows: [[u8; 4]; MAX_ROWS],
    owner: u8,
    read_success: bool,
    set_reply: u32,
    actions: Vec<Action>,
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn store(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn encode(scenario: Scenario) -> Vec<u8> {
    assert!(scenario.tags.len() <= MAX_ROWS);
    assert!((1..=MAX_COMMANDS).contains(&scenario.actions.len()));
    let mut packet = vec![0; REQUEST_BYTES + REPLY_BYTES];
    store(&mut packet, 0, scenario.tags.len() as u32);
    for (index, tag) in scenario.tags.into_iter().enumerate() {
        store(&mut packet, 4 + 4 * index, tag);
    }
    let manager = &mut packet[4 + 4 * MAX_ROWS..][..MANAGER_BYTES];
    for (index, byte) in manager.iter_mut().enumerate() {
        *byte = scenario
            .pattern
            .wrapping_add((index as u32).wrapping_mul(0x9e37_79b9))
            .rotate_left((index % 32) as u32) as u8;
    }
    store(manager, 0x0c, 0);
    manager[0x30] = scenario.owner;
    manager[0x32] = 1;
    for (index, row) in scenario.rows.iter().enumerate() {
        manager[ROW_OFFSET + index * 4..ROW_OFFSET + index * 4 + 4].copy_from_slice(row);
    }
    let header = 4 + 4 * MAX_ROWS + MANAGER_BYTES;
    store(&mut packet, header, u32::from(scenario.read_success));
    store(&mut packet, header + 4, scenario.set_reply);
    store(&mut packet, header + 8, scenario.actions.len() as u32);
    for (index, action) in scenario.actions.into_iter().enumerate() {
        let offset = header + 12 + index * 20;
        let (operation, mode) = match action.kind {
            ManualWeaponAction::Select => (13, 0),
            ManualWeaponAction::Mode(mode) => (1, mode),
        };
        for (word_index, value) in [
            operation,
            action.ordinal as u32,
            mode,
            action.repeat,
            action.active,
        ]
        .into_iter()
        .enumerate()
        {
            store(&mut packet, offset + word_index * 4, value);
        }
    }
    packet
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Event {
    kind: u32,
    first: u32,
    second: u32,
    result: u32,
    active: u32,
    rows: [u8; ROW_BYTES],
}

struct Host {
    tags: Vec<u32>,
    manager: [u8; MANAGER_BYTES],
    read_success: bool,
    set_reply: u32,
    active: u32,
    events: Vec<Event>,
    missing: Option<u32>,
    fail_mode: bool,
    invalid_find: bool,
}

impl Host {
    fn record(&mut self, kind: u32, first: u32, second: u32, result: u32) {
        let mut rows = [0; ROW_BYTES];
        rows.copy_from_slice(&self.manager[ROW_OFFSET..ROW_OFFSET + ROW_BYTES]);
        self.events.push(Event {
            kind,
            first,
            second,
            result,
            active: self.active,
            rows,
        });
    }
}

impl ManualWeaponHost for Host {
    type Error = &'static str;

    fn find(&mut self, start: u32, tag: u32) -> Result<Option<u32>, Self::Error> {
        let found = if self.invalid_find {
            Some(0)
        } else {
            self.tags
                .iter()
                .enumerate()
                .skip(start as usize)
                .find_map(|(index, &value)| (value == tag).then_some(index as u32))
        };
        self.record(1, start, tag, found.unwrap_or(u32::MAX));
        Ok(found)
    }

    fn read_property_one(&mut self, row: u32) -> Result<Option<[u32; 3]>, Self::Error> {
        let found = self.read_success && (row as usize) < self.tags.len();
        self.record(2, row, 1, u32::from(found));
        Ok(found.then_some([0x1234_5678, 0x8765_4321, 0x8000_0000]))
    }

    fn row_state(&self, row: u32) -> Option<ManualWeaponRowState> {
        if row as usize >= self.tags.len() || self.missing == Some(row) {
            return None;
        }
        let offset = ROW_OFFSET + row as usize * 4;
        Some(ManualWeaponRowState {
            permitted: self.manager[offset + 1],
            selected: self.manager[offset + 2],
        })
    }

    fn owner_permitted(&self) -> bool {
        self.manager[0x30] != 0
    }

    fn set_selected(&mut self, row: u32, selected: u8) -> Result<(), Self::Error> {
        if row as usize >= self.tags.len() {
            return Err("selection row");
        }
        self.manager[ROW_OFFSET + row as usize * 4 + 2] = selected;
        Ok(())
    }

    fn set_mode(&mut self, row: u32, mode: u32) -> Result<(), Self::Error> {
        self.record(3, row, mode, self.set_reply);
        if self.fail_mode {
            Err("mode projection")
        } else {
            Ok(())
        }
    }
}

fn decode_host(input: &[u8]) -> Host {
    let count = word(input, 0) as usize;
    assert!(count <= MAX_ROWS);
    let tags = (0..count).map(|index| word(input, 4 + index * 4)).collect();
    let manager_offset = 4 + MAX_ROWS * 4;
    let manager = input[manager_offset..manager_offset + MANAGER_BYTES]
        .try_into()
        .unwrap();
    let header = manager_offset + MANAGER_BYTES;
    Host {
        tags,
        manager,
        read_success: word(input, header) != 0,
        set_reply: word(input, header + 4),
        active: 0,
        events: Vec::new(),
        missing: None,
        fail_mode: false,
        invalid_find: false,
    }
}

fn execute(packet: &mut [u8]) -> u32 {
    let (input, output) = packet.split_at_mut(REQUEST_BYTES);
    let mut host = decode_host(input);
    let header = 4 + MAX_ROWS * 4 + MANAGER_BYTES;
    let count = word(input, header + 8) as usize;
    assert!((1..=MAX_COMMANDS).contains(&count));
    output.fill(0);
    for index in 0..count {
        let offset = header + 12 + index * 20;
        let action = match word(input, offset) {
            13 => ManualWeaponAction::Select,
            1 => ManualWeaponAction::Mode(word(input, offset + 8)),
            _ => panic!("unknown class-2 command"),
        };
        let ordinal = word(input, offset + 4) as i32;
        let repeat = word(input, offset + 12);
        let mut active = word(input, offset + 16);
        host.active = active;
        host.events.clear();
        apply_manual_weapon_action(&mut active, repeat, ordinal, action, &mut host).unwrap();
        assert!(host.events.len() <= MAX_EVENTS);
        let out = &mut output[index * OUTPUT_BYTES..(index + 1) * OUTPUT_BYTES];
        out[..MANAGER_BYTES].copy_from_slice(&host.manager);
        store(out, MANAGER_BYTES, active);
        store(out, MANAGER_BYTES + 4, host.events.len() as u32);
        for (event_index, event) in host.events.iter().enumerate() {
            let start = MANAGER_BYTES + 8 + event_index * EVENT_BYTES;
            for (word_index, value) in [
                event.kind,
                event.first,
                event.second,
                event.result,
                event.active,
            ]
            .into_iter()
            .enumerate()
            {
                store(out, start + word_index * 4, value);
            }
            out[start + 20..start + EVENT_BYTES].copy_from_slice(&event.rows);
        }
    }
    0
}

fn oracle_results(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_WORLD3D_MANUAL_WEAPON_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/world3d_manual_weapon.exe")
        });
    let dll = std::env::var_os("FPARKAN_ORIGINAL_WORLD3D_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\World3D.dll".into());
    let mut command = ProcessCommand::new(exe);
    command.arg(dll).arg("--batch");
    oracle::standalone_results(command, REQUEST_BYTES, REPLY_BYTES, inputs)
}

fn action(kind: ManualWeaponAction, ordinal: i32, repeat: u32, active: u32) -> Action {
    Action {
        kind,
        ordinal,
        repeat,
        active,
    }
}

fn base(tags: Vec<u32>) -> Scenario {
    let rows =
        std::array::from_fn(|index| [0xa0 | index as u8, 1, (index % 2) as u8, 0xe0 | index as u8]);
    Scenario {
        pattern: 0x8123_4567,
        tags,
        rows,
        owner: 1,
        read_success: false,
        set_reply: 1,
        actions: vec![action(ManualWeaponAction::Select, 1, 0, 1)],
    }
}

#[test]
fn explicit_toggle_and_group_writes_preserve_callback_order() {
    let mut scenario = base(vec![2, 24, 2, 24]);
    scenario.rows[0][2] = 0;
    scenario.rows[2][2] = 2;
    let packet = encode(scenario);
    let mut host = decode_host(&packet);
    host.active = 1;
    let mut active = 1;
    apply_manual_weapon_action(&mut active, 0, 2, ManualWeaponAction::Select, &mut host).unwrap();
    assert_eq!(active, 0);
    assert_eq!(host.manager[ROW_OFFSET + 2 * 4 + 2], 0);
    let events: Vec<_> = host
        .events
        .iter()
        .map(|event| (event.kind, event.first, event.second))
        .collect();
    assert_eq!(
        events,
        [
            (1, 0, 2),
            (1, 1, 2),
            (2, 2, 1),
            (1, 0, 24),
            (1, 2, 24),
            (3, 2, 0),
            (3, 3, 2)
        ]
    );
    assert_eq!(host.events[4].rows[2 * 4 + 2], 2);
    assert_eq!(host.events[5].rows[2 * 4 + 2], 0);
    host.events.clear();
    active = 2;
    host.active = active;
    apply_manual_weapon_action(&mut active, 0, -1, ManualWeaponAction::Select, &mut host).unwrap();
    assert_eq!(active, 2);
    let first_set = host.events.iter().find(|event| event.kind == 3).unwrap();
    assert_eq!(first_set.rows[2], 0);
    assert_eq!(host.manager[ROW_OFFSET + 2], 1);
    assert_eq!(host.manager[ROW_OFFSET + 2 * 4 + 2], 1);
}

#[test]
fn boundary_errors_preserve_completed_effects_and_consume_the_command() {
    let packet = encode(base(vec![2, 24, 2]));
    let mut host = decode_host(&packet);
    let mut active = 0;
    apply_manual_weapon_action(&mut active, 0, 2, ManualWeaponAction::Select, &mut host).unwrap();
    assert!(host.events.is_empty());

    active = 1;
    host.fail_mode = true;
    assert_eq!(
        apply_manual_weapon_action(&mut active, 0, 1, ManualWeaponAction::Select, &mut host),
        Err(ManualWeaponError::Host("mode projection"))
    );
    assert_eq!(active, 0);
    assert_eq!(host.manager[ROW_OFFSET + 2], 1);

    let mut host = decode_host(&packet);
    host.missing = Some(0);
    active = 2;
    assert_eq!(
        apply_manual_weapon_action(
            &mut active,
            1,
            1,
            ManualWeaponAction::Mode(0x100),
            &mut host
        ),
        Err(ManualWeaponError::MissingRow { row: 0 })
    );
    assert_eq!(active, 0);

    let mut host = decode_host(&packet);
    host.invalid_find = true;
    active = 1;
    assert_eq!(
        apply_manual_weapon_action(&mut active, 0, 2, ManualWeaponAction::Select, &mut host),
        Err(ManualWeaponError::InvalidLookup { start: 1, found: 0 })
    );
    assert_eq!(active, 0);
}

#[test]
#[ignore = "requires target/oracle/world3d_manual_weapon.exe and original GOG World3D.dll"]
fn native_class2_commands_match_rows_and_callback_order() {
    let mut scenarios = Vec::new();
    let mut full = base(vec![2, 24, 2, 18, 2, 24, 2, 24]);
    full.rows[2][2] = 255;
    full.set_reply = 0;
    full.read_success = true;
    full.actions = vec![
        action(ManualWeaponAction::Select, 2, 0, 1),
        action(ManualWeaponAction::Select, 2, 0, 1),
        action(ManualWeaponAction::Select, -1, 0, 1),
        action(ManualWeaponAction::Select, -1, 0, 1),
        action(ManualWeaponAction::Mode(0x100), 0, 0, 1),
        action(ManualWeaponAction::Mode(0), 0, 0, 1),
    ];
    scenarios.push(full);

    // Exhaust the four-row tag arrangements and the meaningful raw gate values.
    for arrangement in 0..81u32 {
        for selected in [0, 1, 2, 255] {
            for permitted in [0, 1, 2] {
                for owner in [0, 2] {
                    let mut value = arrangement;
                    let tags: Vec<_> = (0..4)
                        .map(|_| {
                            let tag = [2, 24, 18][(value % 3) as usize];
                            value /= 3;
                            tag
                        })
                        .collect();
                    let mut scenario = base(tags);
                    scenario.pattern ^= arrangement.wrapping_mul(0x45d9_f3b);
                    scenario.owner = owner;
                    scenario.read_success = arrangement & 1 != 0;
                    scenario.set_reply = if arrangement & 2 == 0 { 0 } else { 0x8123_4501 };
                    for (index, row) in scenario.rows.iter_mut().enumerate() {
                        row[1] = [permitted, 0, 2, 1][(index + arrangement as usize) % 4];
                        row[2] = [selected, 2, 1, 0][(index + arrangement as usize) % 4];
                    }
                    scenario.actions = vec![
                        action(ManualWeaponAction::Select, 1, 0, 1),
                        action(ManualWeaponAction::Select, 2, 1, 3),
                        action(ManualWeaponAction::Select, -1, 0, 2),
                        action(ManualWeaponAction::Mode(0x100), 0, 0, 1),
                        action(ManualWeaponAction::Mode(0), -2, 0, 1),
                        action(ManualWeaponAction::Select, 5, 1, 2),
                    ];
                    scenarios.push(scenario);
                }
            }
        }
    }
    let inputs: Vec<_> = scenarios.into_iter().map(encode).collect();
    for (index, (input, (result, expected))) in
        inputs.iter().zip(oracle_results(&inputs)).enumerate()
    {
        let mut actual = input.clone();
        assert_eq!(execute(&mut actual), result, "case {index}");
        if actual != expected {
            let first = actual
                .iter()
                .zip(&expected)
                .position(|(a, b)| a != b)
                .unwrap();
            panic!(
                "case {index} differs at byte {first}: Rust {:02x}, native {:02x}",
                actual[first], expected[first]
            );
        }
    }
}
