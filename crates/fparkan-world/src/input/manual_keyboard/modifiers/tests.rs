use super::*;
use std::{path::PathBuf, process::Command};

#[path = "../../../../../../tools/oracle/property.rs"]
mod property;

const SOURCES: usize = 3;
const PER_SOURCE: usize = 8;
const ROWS: usize = SOURCES * PER_SOURCE;
const MODIFIERS: usize = 3;
const LINKS: usize = 6;
const BATCHES: usize = 4;
const EVENTS: usize = 4;
const REQUEST: usize =
    4 + MODIFIERS * (12 + LINKS * 8) + ROWS * 20 + 700 + 4 + BATCHES * (8 + EVENTS * 12);
const SNAPSHOT: usize = MODIFIERS * 4 + ROWS * 8;
const RESPONSE: usize = BATCHES * SNAPSHOT;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Link {
    source: u32,
    index: u32,
}

impl Link {
    fn typed(self) -> ManualModifierLink {
        let source = match self.source {
            0 => ManualOwnerDevice::Keyboard,
            1 => ManualOwnerDevice::Mouse,
            2 => ManualOwnerDevice::Joystick,
            _ => panic!("invalid source"),
        };
        ManualModifierLink {
            source,
            physical_index: self.index,
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Modifier {
    code: u32,
    active: u32,
    links: Vec<Link>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Action {
    required: u32,
    scan: u32,
    direction: u32,
    active: u32,
    stamp: u32,
}

#[derive(Clone, Debug, Default)]
struct Batch {
    epoch: u32,
    events: Vec<[u32; 3]>,
}

#[derive(Clone, Debug)]
struct Case {
    modifiers: Vec<Modifier>,
    actions: Vec<Action>,
    keys: Vec<u8>,
    batches: Vec<Batch>,
}

impl Case {
    fn empty() -> Self {
        Self {
            modifiers: Vec::new(),
            actions: vec![Action::default(); ROWS],
            keys: vec![0; 700],
            batches: Vec::new(),
        }
    }
}

fn put(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn encode(case: Case) -> Vec<u8> {
    assert!(case.modifiers.len() <= MODIFIERS && case.batches.len() <= BATCHES);
    assert_eq!(case.actions.len(), ROWS);
    assert_eq!(case.keys.len(), 700);
    let mut bytes = Vec::with_capacity(REQUEST + RESPONSE);
    put(&mut bytes, case.modifiers.len() as u32);
    for index in 0..MODIFIERS {
        let modifier = case.modifiers.get(index);
        let links = modifier.map_or(&[][..], |m| &m.links);
        assert!(links.len() <= LINKS);
        for word in [
            modifier.map_or(0, |m| m.code),
            modifier.map_or(0, |m| m.active),
            links.len() as u32,
        ] {
            put(&mut bytes, word);
        }
        for index in 0..LINKS {
            let link = links.get(index).copied().unwrap_or_default();
            put(&mut bytes, link.source);
            put(&mut bytes, link.index);
        }
    }
    for action in case.actions {
        for word in [
            action.required,
            action.scan,
            action.direction,
            action.active,
            action.stamp,
        ] {
            put(&mut bytes, word);
        }
    }
    bytes.extend_from_slice(&case.keys);
    put(&mut bytes, case.batches.len() as u32);
    for index in 0..BATCHES {
        let batch = case.batches.get(index);
        let events = batch.map_or(&[][..], |b| &b.events);
        assert!(events.len() <= EVENTS);
        put(&mut bytes, batch.map_or(0, |b| b.epoch));
        put(&mut bytes, events.len() as u32);
        for index in 0..EVENTS {
            for word in events.get(index).copied().unwrap_or_default() {
                put(&mut bytes, word);
            }
        }
    }
    assert_eq!(bytes.len(), REQUEST);
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

struct Reader<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl Reader<'_> {
    fn word(&mut self) -> u32 {
        let word = u32::from_le_bytes(
            self.bytes[self.position..self.position + 4]
                .try_into()
                .unwrap(),
        );
        self.position += 4;
        word
    }

    fn words<const N: usize>(&mut self) -> [u32; N] {
        std::array::from_fn(|_| self.word())
    }
}

fn decode(bytes: &[u8]) -> Case {
    let mut r = Reader { bytes, position: 0 };
    let count = r.word() as usize;
    assert!(count <= MODIFIERS);
    let mut modifiers = Vec::new();
    for _ in 0..MODIFIERS {
        let [code, active, count] = r.words();
        assert!(count as usize <= LINKS);
        let mut links: Vec<_> = (0..LINKS)
            .map(|_| {
                let [source, index] = r.words();
                Link { source, index }
            })
            .collect();
        links.truncate(count as usize);
        modifiers.push(Modifier {
            code,
            active,
            links,
        });
    }
    modifiers.truncate(count);
    let actions = (0..ROWS)
        .map(|_| {
            let [required, scan, direction, active, stamp] = r.words();
            Action {
                required,
                scan,
                direction,
                active,
                stamp,
            }
        })
        .collect();
    let keys = r.bytes[r.position..r.position + 700].to_vec();
    r.position += 700;
    let count = r.word() as usize;
    assert!(count <= BATCHES);
    let mut batches = Vec::new();
    for index in 0..BATCHES {
        let [epoch, n] = r.words();
        assert!(n as usize <= EVENTS);
        let mut events: Vec<_> = (0..EVENTS).map(|_| r.words()).collect();
        events.truncate(n as usize);
        if index < count {
            batches.push(Batch { epoch, events });
        }
    }
    assert_eq!(r.position, REQUEST);
    Case {
        modifiers,
        actions,
        keys,
        batches,
    }
}

struct Rows {
    keyboard: [ManualKeyboardBinding<()>; PER_SOURCE],
    axes: [[ManualAxisRow; PER_SOURCE]; 2],
    required: [[u32; PER_SOURCE]; 2],
}

impl Rows {
    fn new(actions: &[Action]) -> Self {
        let keyboard = std::array::from_fn(|i| {
            let a = actions[i];
            ManualKeyboardBinding {
                code: a.scan,
                event_state: a.direction,
                required_modifier: a.required,
                excluded_modifiers: Box::new([]),
                active: a.active,
                stamped_at: a.stamp,
                command: (),
            }
        });
        let axes = std::array::from_fn(|source| {
            std::array::from_fn(|i| {
                let a = actions[(source + 1) * PER_SOURCE + i];
                ManualAxisRow {
                    scan: a.scan,
                    transition_kind: a.direction,
                    command: 0,
                    value: 0,
                    baseline: 0,
                    duration: 0,
                    active: a.active,
                    started: a.stamp,
                }
            })
        });
        let required = std::array::from_fn(|source| {
            std::array::from_fn(|i| actions[(source + 1) * PER_SOURCE + i].required)
        });
        Self {
            keyboard,
            axes,
            required,
        }
    }

    fn pending(&self, index: usize) -> (u32, u32) {
        if index < PER_SOURCE {
            (self.keyboard[index].active, self.keyboard[index].stamped_at)
        } else {
            let row = &self.axes[index / PER_SOURCE - 1][index % PER_SOURCE];
            (row.active, row.started)
        }
    }
}

impl ManualModifierRows for Rows {
    fn modifier_row(&mut self, link: ManualModifierLink) -> Option<ManualModifierRow<'_>> {
        let index = link.physical_index as usize;
        match link.source {
            ManualOwnerDevice::Keyboard => self
                .keyboard
                .get_mut(index)
                .map(ManualModifierRow::keyboard),
            ManualOwnerDevice::Mouse | ManualOwnerDevice::Joystick => {
                let source = usize::from(link.source == ManualOwnerDevice::Joystick);
                let required = *self.required[source].get(index)?;
                self.axes[source]
                    .get_mut(index)
                    .map(|row| ManualModifierRow::axis(row, required))
            }
        }
    }
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let case = decode(&bytes[..REQUEST]);
    let mut modifiers: Vec<_> = case
        .modifiers
        .iter()
        .map(|m| ManualKeyboardModifier {
            code: m.code,
            active: m.active,
        })
        .collect();
    let links: Vec<Box<[_]>> = case
        .modifiers
        .iter()
        .map(|m| m.links.iter().map(|link| link.typed()).collect())
        .collect();
    let mut rows = Rows::new(&case.actions);
    let mut input = InputSnapshot::default();
    input.keys.copy_from_slice(&case.keys);
    let output = &mut bytes[REQUEST..];
    output.fill(0);
    for (step, batch) in case.batches.iter().enumerate() {
        input.manual_events.clone_from(&batch.events);
        manual_modifiers_f950(&input, &mut modifiers, &links, &mut rows, &batch.epoch).unwrap();
        let mut words = Vec::with_capacity(SNAPSHOT);
        for i in 0..MODIFIERS {
            put(&mut words, modifiers.get(i).map_or(0, |m| m.active));
        }
        for i in 0..ROWS {
            let (active, stamp) = rows.pending(i);
            put(&mut words, active);
            put(&mut words, stamp);
        }
        assert_eq!(words.len(), SNAPSHOT);
        output[step * SNAPSHOT..(step + 1) * SNAPSHOT].copy_from_slice(&words);
    }
    0
}

fn command(stock: bool) -> Command {
    let exe = std::env::var_os("FPARKAN_WORLD3D_MANUAL_MODIFIERS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/world3d_manual_modifiers.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command.current_dir(&root).arg(root.join("World3D.dll"));
    if stock {
        command.arg("--stock");
    }
    command
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    crate::oracle::standalone_results(command(false), REQUEST, RESPONSE, inputs)
}

fn snapshot_word(packet: &[u8], step: usize, word: usize) -> u32 {
    let offset = REQUEST + step * SNAPSHOT + word * 4;
    u32::from_le_bytes(packet[offset..offset + 4].try_into().unwrap())
}

fn pending(packet: &[u8], step: usize, source: usize, index: usize) -> (u32, u32) {
    let word = MODIFIERS + 2 * (source * PER_SOURCE + index);
    (
        snapshot_word(packet, step, word),
        snapshot_word(packet, step, word + 1),
    )
}

fn stock_case() -> Case {
    let mut case = Case::empty();
    case.modifiers.push(Modifier {
        code: 0x2a,
        active: 0,
        links: [2, 3, 4, 5, 0, 1]
            .map(|index| Link { source: 1, index })
            .to_vec(),
    });
    for (index, (required, scan, active, stamp)) in [
        (0, 0x1fe, 1, 11),
        (0, 0x1ff, 2, 0),
        (0x2a, 0x1fe, 2, 0),
        (0x2a, 0x1ff, 2, 0),
        (0x2a, 0x201, 0, 0),
        (0x2a, 0x201, 0, 0),
    ]
    .into_iter()
    .enumerate()
    {
        case.actions[PER_SOURCE + index] = Action {
            required,
            scan,
            direction: 1,
            active,
            stamp,
        };
    }
    case.keys[0x1fe] = 1;
    case.keys[0x201] = 1;
    case.batches = vec![
        Batch {
            epoch: 101,
            events: vec![[1, 0x2a, 0]],
        },
        Batch {
            epoch: 202,
            events: vec![[1, 0x2a, 0]],
        },
        Batch {
            epoch: 202,
            events: vec![[0, 0x2a, 0]],
        },
        Batch {
            epoch: 303,
            events: vec![[1, 0x2a, 0], [0, 0x2a, 0]],
        },
    ];
    case
}

#[test]
fn captured_shift_and_right_button_rows() {
    let mut packet = encode(stock_case());
    assert_eq!(run_packet(&mut packet), 0);
    assert_eq!(snapshot_word(&packet, 0, 0), 1);
    assert_eq!(pending(&packet, 0, 1, 0), (0, 11));
    for index in [4, 5] {
        assert_eq!(pending(&packet, 0, 1, index), (1, 101));
        assert_eq!(pending(&packet, 1, 1, index), (1, 101));
        assert_eq!(pending(&packet, 2, 1, index), (0, 101));
        assert_eq!(pending(&packet, 3, 1, index), (0, 303));
    }
    assert_eq!(pending(&packet, 2, 1, 0), (1, 202));
    assert_eq!(pending(&packet, 3, 1, 0), (1, 303));
    assert_eq!(pending(&packet, 3, 1, 1), (2, 0));
}

#[test]
fn aliases_and_duplicate_modifiers_observe_prior_writes() {
    let mut case = Case::empty();
    case.modifiers = vec![
        Modifier {
            code: 42,
            active: 0,
            links: vec![
                Link {
                    source: 0,
                    index: 0
                };
                2
            ],
        },
        Modifier {
            code: 42,
            active: 99,
            links: vec![Link {
                source: 1,
                index: 0,
            }],
        },
        Modifier {
            code: 54,
            active: 0,
            links: vec![Link {
                source: 0,
                index: 0,
            }],
        },
    ];
    case.actions[0] = Action {
        required: 42,
        scan: 10,
        direction: 1,
        active: 0,
        stamp: 5,
    };
    case.actions[PER_SOURCE] = Action {
        required: 42,
        scan: 10,
        direction: 1,
        active: 2,
        stamp: 6,
    };
    case.keys[10] = 1;
    case.batches = vec![
        Batch {
            epoch: 10,
            events: vec![[7, 42, 2], [1, 54, 1]],
        },
        Batch {
            epoch: 20,
            events: vec![[0, 54, u32::MAX], [1, 42, 0]],
        },
    ];
    let mut packet = encode(case);
    run_packet(&mut packet);
    assert_eq!(snapshot_word(&packet, 0, 0), 7);
    assert_eq!(snapshot_word(&packet, 0, 1), 7);
    assert_eq!(snapshot_word(&packet, 0, 2), 1);
    assert_eq!(pending(&packet, 0, 0, 0), (0, 10));
    assert_eq!(pending(&packet, 0, 1, 0), (2, 6));
    assert_eq!(pending(&packet, 1, 0, 0), (1, 20));
    assert_eq!(snapshot_word(&packet, 1, 0), 1);
    assert_eq!(snapshot_word(&packet, 1, 1), 1);
    assert_eq!(snapshot_word(&packet, 1, 2), 0);
}

#[test]
fn invalid_links_and_keys_report_the_exact_boundary() {
    struct Empty;
    impl ManualModifierRows for Empty {
        fn modifier_row(&mut self, _: ManualModifierLink) -> Option<ManualModifierRow<'_>> {
            None
        }
    }
    let mut input = InputSnapshot::default();
    input.manual_events.push([7, 42, 2]);
    let mut modifiers = [ManualKeyboardModifier {
        code: 42,
        active: 0,
    }];
    let links = [ManualModifierLink {
        source: ManualOwnerDevice::Mouse,
        physical_index: 9,
    }];
    assert_eq!(
        manual_modifiers_f950(
            &input,
            &mut modifiers,
            &[] as &[&[ManualModifierLink]],
            &mut Empty,
            &1
        ),
        Err(ManualModifierError::MissingLinks { modifier: 0 })
    );
    assert_eq!(modifiers[0].active, 7);
    assert_eq!(
        manual_modifiers_f950(&input, &mut modifiers, &[links], &mut Empty, &1),
        Err(ManualModifierError::MissingRow(links[0]))
    );
    let mut actions = vec![Action::default(); ROWS];
    actions[0].scan = 700;
    let mut rows = Rows::new(&actions);
    let links = [ManualModifierLink {
        source: ManualOwnerDevice::Keyboard,
        physical_index: 0,
    }];
    assert_eq!(
        manual_modifiers_f950(&input, &mut modifiers, &[links], &mut rows, &1),
        Err(ManualModifierError::KeyOutsideSnapshot { scan: 700 })
    );
}

fn matrix_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for state in 0..3 {
        for device in 0..3 {
            for key in 0..3 {
                for direction in 0..3 {
                    for active in [0, 1, 2, u32::MAX] {
                        for matches in [false, true] {
                            let mut case = Case::empty();
                            case.modifiers.push(Modifier {
                                code: 42,
                                active: 99,
                                links: vec![Link {
                                    source: 1,
                                    index: 0,
                                }],
                            });
                            case.actions[PER_SOURCE] = Action {
                                required: if matches { 42 } else { 0 },
                                scan: 0x201,
                                direction,
                                active,
                                stamp: 0x1234_5678,
                            };
                            case.keys[0x201] = key;
                            case.batches.push(Batch {
                                epoch: 0x5566_7788,
                                events: vec![[state, 42, device]],
                            });
                            cases.push(case);
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases.len(), 648);
    cases
}

#[test]
#[ignore = "requires x86 modifier oracle and original GOG World3D.dll"]
fn finite_matrix_matches_original() {
    let inputs: Vec<_> = matrix_cases().into_iter().map(encode).collect();
    for (input, (eax, expected)) in inputs.iter().zip(native(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), eax);
        assert_eq!(actual, expected);
    }
}

#[test]
#[ignore = "requires x86 modifier oracle, GOG World3D.dll and stock TBL profiles"]
fn stock_profiles_match_original() {
    let output = command(true).output().expect("stock oracle");
    assert!(output.status.success(), "stock oracle: {:?}", output.status);
    assert_eq!(output.stdout.len(), 12 * (REQUEST + RESPONSE));
    for (index, record) in output.stdout.chunks_exact(REQUEST + RESPONSE).enumerate() {
        let case = decode(&record[..REQUEST]);
        assert_eq!(case.modifiers.len(), 1);
        assert_eq!(case.modifiers[0].code, 0x2a);
        assert_eq!(
            case.modifiers[0].links,
            [2, 3, 4, 5, 0, 1].map(|index| Link { source: 1, index })
        );
        assert_eq!(case.batches[0].epoch, [101, 202, 202, 303][index % 4]);
        let mut actual = record.to_vec();
        run_packet(&mut actual);
        assert_eq!(
            actual,
            record,
            "stock profile {} step {}",
            index / 4,
            index % 4
        );
    }
}

#[test]
#[ignore = "requires x86 modifier oracle and original GOG World3D.dll"]
fn generated_matches_original() {
    use proptest::{collection, prelude::*, sample};

    let word =
        || prop_oneof![4 => sample::select(vec![0, 1, 2, 3, 42, 54, u32::MAX]), 1 => any::<u32>()];
    let code = || prop_oneof![5 => sample::select(vec![0, 42, 54]), 1 => any::<u32>()];
    let scan = || sample::select(vec![0, 42, 0x1fe, 0x1ff, 0x201, 699]);
    let link = (0u32..SOURCES as u32, 0u32..PER_SOURCE as u32)
        .prop_map(|(source, index)| Link { source, index });
    let modifier = (code(), word(), collection::vec(link, 0..=LINKS))
        .prop_map(|(code, active, links)| Modifier {
            code,
            active,
            links,
        })
        .boxed();
    let action = (code(), scan(), word(), word(), any::<u32>())
        .prop_map(|(required, scan, direction, active, stamp)| Action {
            required,
            scan,
            direction,
            active,
            stamp,
        })
        .boxed();
    let event = (word(), code(), word())
        .prop_map(|(a, b, c)| [a, b, c])
        .boxed();
    let batch = (any::<u32>(), collection::vec(event, 0..=EVENTS))
        .prop_map(|(epoch, events)| Batch { epoch, events })
        .boxed();
    let keys = collection::vec(0u8..=2, 6);
    let strategy = (
        collection::vec(modifier, 0..=MODIFIERS),
        collection::vec(action, ROWS),
        keys,
        collection::vec(batch, 0..=BATCHES),
    )
        .prop_map(|(modifiers, actions, keys, batches)| {
            let mut case = Case::empty();
            case.modifiers = modifiers;
            case.actions = actions;
            for (scan, key) in [0, 42, 0x1fe, 0x1ff, 0x201, 699].into_iter().zip(keys) {
                case.keys[scan] = key;
            }
            case.batches = batches;
            case
        })
        .boxed();
    for seed in [property::seed(0xf950), 0] {
        property::compare(
            "World3D.dll RVA 0xf950",
            seed,
            1024,
            strategy.clone(),
            encode,
            native,
            run_packet,
        );
    }
}
