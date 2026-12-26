use super::*;
use proptest::{collection, prelude::*, sample};
use std::{convert::Infallible, path::PathBuf, process::Command};

#[path = "../../../../../tools/oracle/property.rs"]
mod property;

const MANAGER_BYTES: usize = 0x170;
const MANAGER_OFFSET: usize = 17 * 4;
const REQUEST: usize = MANAGER_OFFSET + MANAGER_BYTES;
const EVENTS: usize = 64;
const EVENT_WORDS: usize = 12;
const RESPONSE: usize = 8 + MANAGER_BYTES + EVENTS * EVENT_WORDS * 4;

#[derive(Debug)]
struct Case {
    read: bool,
    row: u32,
    flags: u32,
    tags: Vec<u32>,
    metadata: Option<u32>,
    kind: Option<u32>,
    setter_reply: u32,
    manager: Vec<u8>,
}

fn encode(case: Case) -> Vec<u8> {
    let mut tags = [0; 8];
    tags[..case.tags.len()].copy_from_slice(&case.tags);
    let mut input: Vec<u8> = [
        u32::from(!case.read),
        case.row,
        case.flags,
        case.tags.len() as u32,
    ]
    .into_iter()
    .chain(tags)
    .chain([
        u32::from(case.metadata.is_some()),
        case.metadata.unwrap_or(0),
        u32::from(case.kind.is_some()),
        case.kind.unwrap_or(0),
        case.setter_reply,
    ])
    .flat_map(u32::to_le_bytes)
    .collect();
    input.extend(case.manager);
    assert_eq!(input.len(), REQUEST);
    input.resize(REQUEST + RESPONSE, 0);
    input
}

fn read_word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn write_word(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

struct Host {
    row: u32,
    tags: Vec<u32>,
    metadata: Option<u32>,
    owner_kind: Option<u32>,
    reply: u32,
    events: Vec<[u32; EVENT_WORDS]>,
}

impl Host {
    fn record(&mut self, state: &ManualFlagState, kind: u32, args: [u32; 4], result: u32) {
        self.events.push([
            args[0],
            args[1],
            args[2],
            args[3],
            kind,
            result,
            u32::from_le_bytes(state.rows[row_index(self.row)]),
            state.owner_pose_words[0],
            state.owner_pose_words[1],
            u32::from(u16::from_le_bytes(state.owner_pose_bytes)),
            state.owner_pose_reference,
            u32::from(state.device_pose_pending),
        ]);
    }
}

impl ManualFlagHost for Host {
    type Error = Infallible;

    fn read_owner_pose(
        &mut self,
        state: &ManualFlagState,
        slot: u32,
        value: &mut [u32; 3],
    ) -> Result<(), Self::Error> {
        self.record(state, 1, [slot, value[0], value[1], value[2]], 0);
        *value = [0x3f80_0000, 0x4000_0000, 0x4040_0000];
        Ok(())
    }

    fn device_tag(&mut self, state: &ManualFlagState, row: u32) -> Result<u32, Self::Error> {
        let tag = self.tags[row as usize];
        self.record(state, 2, [row, 0, 0, 0], tag);
        Ok(tag)
    }

    fn device_metadata_flags(
        &mut self,
        state: &ManualFlagState,
        row: u32,
    ) -> Result<Option<u32>, Self::Error> {
        self.record(
            state,
            3,
            [row, 0x64, self.metadata.unwrap_or(0), 0],
            u32::from(self.metadata.is_some()),
        );
        Ok(self.metadata)
    }

    fn find_device(
        &mut self,
        state: &ManualFlagState,
        start: u32,
        tag: u32,
    ) -> Result<Option<u32>, Self::Error> {
        let found = self
            .tags
            .iter()
            .enumerate()
            .skip(start as usize)
            .find(|&(_, &current)| current == tag)
            .map(|(index, _)| index as u32);
        self.record(state, 4, [start, tag, 0, 0], found.unwrap_or(u32::MAX));
        Ok(found)
    }

    fn owner_kind(&mut self, state: &ManualFlagState) -> Result<Option<u32>, Self::Error> {
        self.record(
            state,
            5,
            [0x10, 0, 0, 0],
            u32::from(self.owner_kind.is_some()),
        );
        if let Some(kind) = self.owner_kind {
            self.record(state, 6, [0; 4], kind);
        }
        Ok(self.owner_kind)
    }

    fn set_device_mode(
        &mut self,
        state: &ManualFlagState,
        row: u32,
        mode: u32,
    ) -> Result<(), Self::Error> {
        self.record(state, 7, [row, mode, 0, 0], self.reply);
        Ok(())
    }

    fn write_device_pose(
        &mut self,
        state: &ManualFlagState,
        row: u32,
        value: [u32; 3],
    ) -> Result<(), Self::Error> {
        self.record(state, 8, [row, value[0], value[1], value[2]], 0);
        Ok(())
    }
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    let (input, reply) = bytes.split_at_mut(REQUEST);
    let read = read_word(input, 0) == 0;
    let row = read_word(input, 4);
    let flags = read_word(input, 8);
    let row_count = read_word(input, 12) as usize;
    let mut host = Host {
        row,
        tags: (0..row_count)
            .map(|index| read_word(input, 16 + 4 * index))
            .collect(),
        metadata: (read_word(input, 48) != 0).then(|| read_word(input, 52)),
        owner_kind: (read_word(input, 56) != 0).then(|| read_word(input, 60)),
        reply: read_word(input, 64),
        events: Vec::new(),
    };
    let manager = &input[MANAGER_OFFSET..];
    let mut state = ManualFlagState {
        rows: std::array::from_fn(|row| {
            manager[0x58 + row * 4..0x5c + row * 4].try_into().unwrap()
        }),
        owner_pose_words: [read_word(manager, 0x20), read_word(manager, 0x24)],
        owner_pose_bytes: manager[0x28..0x2a].try_into().unwrap(),
        owner_pose_reference: read_word(manager, 0x2c),
        device_pose_pending: manager[0x3c],
    };
    let result = if read {
        manual_row_flags_f000(&state.rows, row).expect("valid oracle row")
    } else {
        set_manual_row_flags_ed20(&mut state, row, flags, &mut host).expect("valid oracle input");
        0
    };

    let (header, payload) = reply.split_at_mut(8);
    write_word(header, 0, result);
    assert!(host.events.len() <= EVENTS);
    write_word(header, 4, host.events.len() as u32);
    let (output, events) = payload.split_at_mut(MANAGER_BYTES);
    output.copy_from_slice(manager);
    write_word(output, 0x20, state.owner_pose_words[0]);
    write_word(output, 0x24, state.owner_pose_words[1]);
    output[0x28..0x2a].copy_from_slice(&state.owner_pose_bytes);
    write_word(output, 0x2c, state.owner_pose_reference);
    output[0x3c] = state.device_pose_pending;
    for (bytes, row) in output[0x58..].chunks_exact_mut(4).zip(state.rows) {
        bytes.copy_from_slice(&row);
    }
    events.fill(0);
    for (bytes, word) in events
        .chunks_exact_mut(4)
        .zip(host.events.into_iter().flatten())
    {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_MANUAL_POLICY_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/oracle/manual_policy.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command.arg("--world").arg(root.join("World3D.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires the standalone x86 manual-policy oracle and the GOG World3D.dll"]
fn chosen_rows_match_the_original() {
    let mut inputs = Vec::new();
    let cases = [
        (true, u32::MAX, 0, vec![], None, None),
        (true, 0x45, 2, vec![], None, None),
        (true, 0, 0, vec![], None, None),
        (false, u32::MAX, 1, vec![], None, None),
        (false, 0x45, 0, vec![], None, None),
        (false, 0, 2, vec![1], None, None),
        (false, 0, 2, vec![4], None, None),
        (false, 0, 1, vec![2], Some(4), None),
        (false, 0, 3, vec![2], None, None),
        (false, 2, 3, vec![2, 24, 2, 24], Some(0), None),
        (
            false,
            2,
            3,
            vec![2, 24, 2, 24],
            Some(0),
            Some(HERO_SCENE_KIND),
        ),
        (false, 2, 3, vec![2, 24, 2, 24], Some(4), None),
        (false, 2, 3, vec![2, 24, 2], Some(4), None),
        (false, 7, 3, vec![2; 8], Some(4), None),
    ];
    for (read, row, flags, tags, metadata, kind) in cases {
        inputs.push(encode(Case {
            read,
            row,
            flags,
            tags,
            metadata,
            kind,
            setter_reply: 0,
            manager: (0..MANAGER_BYTES).map(|offset| offset as u8).collect(),
        }));
    }
    for (mut input, (code, expected)) in inputs.clone().into_iter().zip(original(&inputs)) {
        assert_eq!(run_packet(&mut input), code);
        assert_eq!(input, expected);
    }
}

#[test]
#[ignore = "requires the standalone x86 manual-policy oracle and the GOG World3D.dll"]
fn generated_rows_match_the_original() {
    let tags = collection::vec(sample::select(vec![0u32, 1, 2, 2, 4, 24, 30]), 0..=8);
    let raw_flags = prop_oneof![5 => 0u32..8, 2 => any::<u32>()];
    let metadata = prop_oneof![2 => Just(None), 3 => (0u32..8).prop_map(Some), 1 => any::<u32>().prop_map(Some)];
    let kind = prop_oneof![
        Just(None),
        Just(Some(HERO_SCENE_KIND)),
        any::<u32>().prop_map(Some)
    ];
    let cases = (
        any::<bool>(),
        any::<bool>(),
        0u32..0x46,
        raw_flags,
        tags,
        metadata,
        kind,
        prop_oneof![Just(0), Just(1), any::<u32>()],
        collection::vec(any::<u8>(), MANAGER_BYTES),
    )
        .prop_map(
            |(read, sentinel, index, flags, tags, metadata, kind, setter_reply, manager)| {
                let row = if sentinel || (!read && tags.is_empty()) {
                    if index & 1 == 0 {
                        u32::MAX
                    } else {
                        GLOBAL_ROW
                    }
                } else if read {
                    index
                } else {
                    index % tags.len() as u32
                };
                Case {
                    read,
                    row,
                    flags,
                    tags,
                    metadata,
                    kind,
                    setter_reply,
                    manager,
                }
            },
        );
    property::compare(
        "World3D.dll RVA 0xed20 and 0xf000",
        property::seed(0xed20),
        1024,
        cases,
        encode,
        original,
        run_packet,
    );
}
