use super::*;
use std::path::Path;
use std::process::Command;

mod coordinates;
mod manager;
mod node;
mod owner;
mod simple;
mod spatial;
mod temporal;

fn motion(words: &mut [[u32; 3]; 4]) -> EffectGroupMotion<'_> {
    let [requested, velocity, angular_input, displacement_velocity] = words;
    EffectGroupMotion {
        requested,
        velocity,
        angular_input,
        displacement_velocity,
    }
}

#[test]
fn condition_modes_preserve_the_native_return_word() {
    let mut row = [0; 25];
    let mut conditions = [0; 16];
    assert_eq!(effect_condition_22c0(&conditions, &row), 1);
    row[0] = 0x4000_0000;
    row[1] = 0x1234_0003;
    row[2] = 1;
    assert_eq!(effect_condition_22c0(&conditions, &row), 0x1234_0001);
    conditions[0] = 0xff;
    assert_eq!(effect_condition_22c0(&conditions, &row), 0x1234_0000);
    row[0] = 0x2000_0000;
    assert_eq!(effect_condition_22c0(&conditions, &row), 0x1234_0000);
    row[1] = 0x1234_0000;
    assert_eq!(effect_condition_22c0(&conditions, &row), 0x1234_0001);
}

const REQUEST: usize = 116;
const RESULT: usize = 4;

fn packet(conditions: [u8; 16], flags: [u32; 3]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESULT];
    bytes[..16].copy_from_slice(&conditions);
    for (i, word) in flags.into_iter().enumerate() {
        bytes[16 + i * 4..20 + i * 4].copy_from_slice(&word.to_le_bytes());
    }
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let conditions = bytes[..16].try_into().unwrap();
    let row = std::array::from_fn(|i| {
        u32::from_le_bytes(bytes[16 + 4 * i..20 + 4 * i].try_into().unwrap())
    });
    let value = effect_condition_22c0(&conditions, &row);
    bytes[REQUEST..].copy_from_slice(&value.to_le_bytes());
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_EFFECT_GROUP_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-effect-group.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:/GOG Games/Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root).arg("--stdio");
    crate::oracle::standalone_results(command, REQUEST, RESULT, inputs)
}

#[test]
#[ignore = "requires the 32-bit control-effect-group.exe and GOG DLLs"]
fn conditions_match_original() {
    let mut inputs = Vec::new();
    for flags in [0, 0x2000_0000, 0x4000_0000, 0x6000_0000] {
        for bit in 0..16 {
            for (actual, mask, desired) in [
                (0, 0, 0),
                (0, 1_u32 << bit, 0),
                (0, 1_u32 << bit, 1_u32 << bit),
                (1_u32 << bit, 1_u32 << bit, 0),
                (1_u32 << bit, 1_u32 << bit, 1_u32 << bit),
            ] {
                let conditions =
                    std::array::from_fn(|i| if actual & (1 << i) != 0 { 0x80 } else { 0 });
                inputs.push(packet(conditions, [flags, 0x5a5a_0000 | mask, desired]));
            }
        }
    }
    for (input, (_, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        run(&mut actual);
        assert_eq!(actual, expected);
    }
}

#[test]
#[ignore = "requires the 32-bit control-effect-group.exe and GOG DLLs"]
fn generated_conditions_match_original() {
    use crate::property;
    use proptest::prelude::*;
    property::compare(
        "Control.dll RVA 0x22c0",
        property::seed(0x22c0),
        1024,
        (
            any::<[u8; 16]>(),
            prop_oneof![Just(0), Just(0x2000_0000), Just(0x4000_0000), any::<u32>()],
            any::<u32>(),
            any::<u32>(),
        ),
        |(conditions, flags, mask, desired)| packet(conditions, [flags, mask, desired]),
        original,
        run,
    );
}

#[derive(Debug, PartialEq, Eq)]
enum Event {
    ClockControl([u32; 3]),
    Manager(EffectManagerCommand, u32),
    ManagerContext([u32; 2], u32),
    Schedule(u32, [u32; 2], u32, u32),
    Release(u32, u8),
    Coordinate(EffectCoordinateSlot, [u32; 3]),
    SpatialSource(u32),
    Find([u8; 64]),
    ClockIndex(u32),
    NodeDelta(u32, u32, u32),
    NodeStage(u32, u32),
    Scene(u32),
    Create(u32, [u32; 2], u32),
    ScenePosition([u32; 2], [u32; 4]),
    Position(u32, [u32; 3]),
    Transform(u32, u32, [u32; 4]),
    Matrix(u32, u32, [u32; 16]),
}

struct Host {
    events: Vec<Event>,
    available: bool,
    scene: u32,
    fail_create: bool,
    clock_index: u32,
    position_result: [u32; 4],
    clock_available: bool,
    source_available: bool,
    schedule_available: bool,
    link_replacement: u32,
    node_amount: u32,
    node_dirty: bool,
    node_dirty_after: Option<bool>,
}

impl EffectGroupHost for Host {
    type Error = ();
    fn manager_present(&self) -> bool {
        self.available
    }
    fn spatial_source_present(&self) -> bool {
        self.source_available
    }
    fn spatial_source(
        &mut self,
        mode: u32,
        output: &mut [u32; 4],
        _: &mut EffectArithmetic<'_>,
    ) -> Result<(), ()> {
        assert_eq!(*output, [0; 4]);
        self.events.push(Event::SpatialSource(mode));
        *output = self.position_result;
        Ok(())
    }
    fn manager_command(
        &mut self,
        command: EffectManagerCommand,
        id: u32,
        _: &mut EffectArithmetic<'_>,
    ) -> Result<(), ()> {
        self.events.push(Event::Manager(command, id));
        Ok(())
    }
    fn manager_context(
        &mut self,
        id: u32,
        context: [u32; 2],
        _: &mut EffectArithmetic<'_>,
    ) -> Result<(), ()> {
        self.events.push(Event::ManagerContext(context, id));
        Ok(())
    }
    fn schedule_target_present(&self) -> bool {
        self.schedule_available
    }
    fn schedule_owner(
        &mut self,
        selector: u32,
        payload: [u32; 2],
        owner: &mut EffectGroupOwnerState,
        _: &mut EffectArithmetic<'_>,
    ) -> Result<(), ()> {
        self.events.push(Event::Schedule(
            selector,
            payload,
            owner.selector,
            owner.scheduled_clock,
        ));
        Ok(())
    }
    fn release_owner_link(
        &mut self,
        owner: &mut EffectGroupOwnerState,
        _: &mut EffectArithmetic<'_>,
    ) -> Result<(), ()> {
        self.events
            .push(Event::Release(owner.link, owner.link_active));
        owner.link = self.link_replacement;
        Ok(())
    }
    fn owner_coordinates(
        &mut self,
        slot: EffectCoordinateSlot,
        position: [u32; 3],
        _: &mut EffectGroupState,
        _: &mut EffectGroupMotion<'_>,
        _: &mut EffectArithmetic<'_>,
    ) -> Result<(), ()> {
        self.events.push(Event::Coordinate(slot, position));
        Ok(())
    }
    fn clock_present(&self) -> bool {
        self.clock_available
    }
    fn clock_control(&mut self, args: [u32; 3], _: &mut EffectArithmetic<'_>) -> Result<(), ()> {
        self.events.push(Event::ClockControl(args));
        Ok(())
    }
    fn find(&mut self, names: &[u8; 64], _: &mut EffectArithmetic<'_>) -> Result<u32, ()> {
        self.events.push(Event::Find(*names));
        Ok(99)
    }
    fn clock_index(&mut self, group: u32, _: &mut EffectArithmetic<'_>) -> Result<u32, ()> {
        self.events.push(Event::ClockIndex(group));
        Ok(self.clock_index)
    }
    fn node_amount(&mut self) -> Result<u32, ()> {
        Ok(self.node_amount)
    }
    fn node_delta(
        &mut self,
        ordinal: u32,
        delta: u32,
        accumulate: u32,
        _: &mut EffectArithmetic<'_>,
    ) -> Result<(), ()> {
        self.events
            .push(Event::NodeDelta(ordinal, delta, accumulate));
        if let Some(dirty) = self.node_dirty_after {
            self.node_dirty = dirty;
        }
        Ok(())
    }
    fn node_stage_requested(&self) -> bool {
        self.node_dirty
    }
    fn node_stage(
        &mut self,
        ordinal: u32,
        effects: u32,
        _: &mut EffectArithmetic<'_>,
    ) -> Result<(), ()> {
        self.events.push(Event::NodeStage(ordinal, effects));
        Ok(())
    }
    fn scene_clock(&mut self, _: &mut EffectArithmetic<'_>) -> Result<u32, ()> {
        self.scene = self.scene.wrapping_add(1);
        self.events.push(Event::Scene(self.scene));
        Ok(self.scene)
    }
    fn create(
        &mut self,
        resource: u32,
        context: [u32; 2],
        selector: u32,
        _: &mut EffectArithmetic<'_>,
    ) -> Result<(), ()> {
        self.events.push(Event::Create(resource, context, selector));
        if self.fail_create {
            Err(())
        } else {
            Ok(())
        }
    }
    fn scene_position(
        &mut self,
        context: [u32; 2],
        output: &mut [u32; 4],
        reference: &[u32; 4],
        _: &mut EffectArithmetic<'_>,
    ) -> Result<(), ()> {
        self.events.push(Event::ScenePosition(context, *reference));
        *output = self.position_result;
        Ok(())
    }
    fn position(
        &mut self,
        selector: u32,
        position: [u32; 3],
        _: &mut EffectArithmetic<'_>,
    ) -> Result<(), ()> {
        self.events.push(Event::Position(selector, position));
        Ok(())
    }
    fn transform(
        &mut self,
        selector: u32,
        mode: u32,
        transform: [u32; 4],
        _: &mut EffectArithmetic<'_>,
    ) -> Result<(), ()> {
        self.events
            .push(Event::Transform(selector, mode, transform));
        Ok(())
    }
    fn matrix(
        &mut self,
        selector: u32,
        mode: u32,
        matrix: [u32; 16],
        _: &mut EffectArithmetic<'_>,
    ) -> Result<(), ()> {
        self.events.push(Event::Matrix(selector, mode, matrix));
        Ok(())
    }
}

fn state() -> EffectGroupState {
    EffectGroupState {
        conditions: [0; 16],
        condition_tail: 0x80,
        serial: u32::MAX,
        owner: EffectGroupOwnerState::default(),
    }
}

fn inputs<'a>(
    groups: &'a [&'a [EffectRow]],
    points: &'a [EffectPoint],
    scale: [u32; 3],
) -> EffectGroupInputs<'a> {
    EffectGroupInputs {
        groups,
        group_values: &[0, 1, 2],
        points,
        scale,
        scene_reference: [0xfff, 0, 0, 1],
    }
}

fn host() -> Host {
    Host {
        events: Vec::new(),
        available: true,
        scene: 10,
        fail_create: false,
        clock_index: 3,
        position_result: [1, 2, 3, 4],
        clock_available: true,
        source_available: true,
        schedule_available: true,
        link_replacement: 0,
        node_amount: 0,
        node_dirty: false,
        node_dirty_after: None,
    }
}

fn point(key: u32, node: u32) -> EffectPoint {
    EffectPoint {
        key,
        node,
        point: CameraPoint {
            node,
            position: [[0, 0x3f80_0000, 0x4000_0000][key as usize], 0, 0],
            direction: [0x3f80_0000, [0, 0x3f00_0000, 0x3f80_0000][key as usize], 0],
        },
    }
}

#[test]
fn node_and_three_point_rows_preserve_callback_order_and_serial() {
    let mut rows = [[0; 25]; 2];
    rows[0][3] = 3;
    rows[0][4] = 5;
    rows[0][7] = u32::MAX;
    rows[1][3] = 4;
    rows[1][4..7].copy_from_slice(&[0, 1, 2]);
    rows[1][7] = 0x1234;
    let points = [point(0, 70), point(1, 71), point(2, 72)];
    let mut state = state();
    let mut host = host();
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut fp = EffectArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        normalize_cell: &mut cell,
    };
    play_effect_group_2800(
        &mut state,
        &mut motion(&mut [[0; 3]; 4]),
        &inputs(&[&rows], &points, [0x3f80_0000; 3]),
        0,
        &mut fp,
        &mut host,
    )
    .unwrap();
    assert_eq!(state.serial, 0);
    assert_eq!(state.conditions[15], 0x80);
    assert_eq!(
        &host.events[..7],
        &[
            Event::Find([0; 64]),
            Event::ClockIndex(0),
            Event::Scene(11),
            Event::Create(99, [11, 7], 0),
            Event::Scene(12),
            Event::ScenePosition([12, 7], [0xfff, 0, 0, 1]),
            Event::Position(0, [4; 3]),
        ]
    );
    assert_eq!(host.events[7], Event::Transform(0, 1, [1, 2, 3, 4]));
    assert_eq!(host.events[8], Event::Find([0; 64]));
    assert_eq!(host.events[9], Event::Scene(13));
    assert_eq!(host.events[10], Event::Create(99, [13, 70], 0x1234));
    let mut expected_stack = X87Stack::EMPTY;
    let mut expected_cell = 0;
    let mut expected_mxcsr = 0x1f80;
    let matrix = type4_matrix_2800(
        &mut expected_stack,
        points.map(|p| p.point),
        [0x3f80_0000; 3],
        &mut expected_mxcsr,
        &mut expected_cell,
    );
    assert_eq!(host.events[11], Event::Matrix(0x1234, 1, matrix));
    assert_eq!(stack.status, expected_stack.status);
    assert_eq!(stack.tags, expected_stack.tags);
    assert_eq!(mxcsr, expected_mxcsr);
    assert_eq!(cell, expected_cell);
}

#[test]
fn conditional_blocks_force_only_an_unstarted_end() {
    let mut rows = [[0; 25]; 6];
    for (index, row) in rows.iter_mut().enumerate() {
        row[0] = 0x4000_0000;
        row[3] = 3;
        row[7] = index as u32;
    }
    // A zero mask in the 0x40000000 mode always rejects.
    rows[0][0] |= 0x8000_0000;
    rows[1][0] |= 0x1000_0000;
    rows[2][0] |= 0x8000_0000;
    rows[3][0] = 0;
    rows[4][0] |= 0x1000_0000;
    rows[5][0] = 0;
    let mut state = state();
    let mut host = host();
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut fp = EffectArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        normalize_cell: &mut cell,
    };
    play_effect_group_2800(
        &mut state,
        &mut motion(&mut [[0; 3]; 4]),
        &inputs(&[&rows], &[], [0; 3]),
        0,
        &mut fp,
        &mut host,
    )
    .unwrap();
    let selectors: Vec<_> = host
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Create(_, _, selector) => Some(*selector),
            _ => None,
        })
        .collect();
    assert_eq!(selectors, [1, 3, 5]);
}

#[test]
fn skipped_groups_and_failed_callbacks_keep_prior_writes() {
    let mut row = [0; 25];
    row[3] = 3;
    row[7] = u32::MAX;
    let mut state = state();
    let mut host = host();
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut fp = EffectArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        normalize_cell: &mut cell,
    };
    let before = state.clone();
    play_effect_group_2800(
        &mut state,
        &mut motion(&mut [[0; 3]; 4]),
        &inputs(&[&[row]], &[], [0; 3]),
        1,
        &mut fp,
        &mut host,
    )
    .unwrap();
    assert_eq!(state, before);
    host.available = false;
    play_effect_group_2800(
        &mut state,
        &mut motion(&mut [[0; 3]; 4]),
        &inputs(&[&[row]], &[], [0; 3]),
        0,
        &mut fp,
        &mut host,
    )
    .unwrap();
    assert!(host.events.is_empty());
    assert_eq!(state.serial, u32::MAX);
    host.available = true;
    host.fail_create = true;
    assert_eq!(
        play_effect_group_2800(
            &mut state,
            &mut motion(&mut [[0; 3]; 4]),
            &inputs(&[&[row]], &[], [0; 3]),
            0,
            &mut fp,
            &mut host
        ),
        Err(EffectGroupError::Host(()))
    );
    assert_eq!(state.serial, 0);
    assert_eq!(host.events.len(), 4);
}

const GROUP_REQUEST: usize = 312;
const GROUP_RESULT: usize = 728;

fn group_original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_EFFECT_GROUP_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-effect-group.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:/GOG Games/Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root).arg("--group");
    crate::oracle::standalone_results(command, GROUP_REQUEST, GROUP_RESULT, inputs)
}

fn group_packet(words: [u32; 78]) -> Vec<u8> {
    let mut bytes: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(GROUP_REQUEST + GROUP_RESULT, 0xa5);
    bytes
}

fn group_input(kind: u32, mode: u32) -> [u32; 78] {
    let mut words = [0; 78];
    words[3] = kind;
    words[4..7].copy_from_slice(&[0, 1, 2]);
    words[7] = u32::MAX;
    for (i, word) in words[9..25].iter_mut().enumerate() {
        *word = 0x4141_4100 + i as u32;
    }
    words[29] = 0x80;
    words[30] = u32::MAX;
    words[32] = 3;
    words[33] = 10;
    words[34..38].copy_from_slice(&[1, 2, 3, 4]);
    words[38..41].fill(0x3f80_0000);
    for i in 0..3 {
        let point = &mut words[41 + 9 * i..50 + 9 * i];
        point[2] = i as u32;
        point[3] = [0, 0x3f80_0000, 0x4000_0000][i];
        point[6] = 0x3f80_0000;
        point[7] = [0, 0x3f00_0000, 0x3f80_0000][i];
    }
    words[68..71].copy_from_slice(&[0, 1, 2]);
    words[71..74].copy_from_slice(&[70, 71, 72]);
    words[74] = 1;
    words[75] = 0x1f80;
    words[76] = mode;
    words
}

fn run_group(bytes: &mut [u8]) -> u32 {
    let words: [u32; 78] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    let row = words[..25].try_into().unwrap();
    let conditions = bytes[100..116].try_into().unwrap();
    let mut state = EffectGroupState {
        conditions,
        condition_tail: words[29] as u8,
        serial: words[30],
        owner: EffectGroupOwnerState::default(),
    };
    let points: [EffectPoint; 32] = std::array::from_fn(|i| {
        let source = i % 3;
        let p = &words[41 + 9 * source..50 + 9 * source];
        EffectPoint {
            key: if i < 3 {
                words[68 + i]
            } else {
                0x8000_0000 + i as u32
            },
            node: words[71 + source],
            point: CameraPoint {
                node: p[2],
                position: p[3..6].try_into().unwrap(),
                direction: p[6..9].try_into().unwrap(),
            },
        }
    });
    let mut stack = X87Stack::EMPTY;
    if words[76] >= 1 {
        stack.fld_m32(0x3fc0_0000);
    }
    if words[76] >= 2 {
        stack.fld_m32(0xc010_0000);
        stack.status |= 0x0020;
    }
    let mut mxcsr = words[75];
    let mut cell = 0;
    let mut host = Host {
        events: Vec::new(),
        available: words[74] != 0,
        scene: words[33],
        fail_create: false,
        clock_index: words[32],
        position_result: words[34..38].try_into().unwrap(),
        clock_available: true,
        source_available: true,
        schedule_available: true,
        link_replacement: 0,
        node_amount: 0,
        node_dirty: false,
        node_dirty_after: None,
    };
    play_effect_group_2800(
        &mut state,
        &mut motion(&mut [[0; 3]; 4]),
        &EffectGroupInputs {
            group_values: &[words[77]],
            ..inputs(&[&[row]], &points, words[38..41].try_into().unwrap())
        },
        words[31],
        &mut EffectArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            normalize_cell: &mut cell,
        },
        &mut host,
    )
    .unwrap();
    let result = &mut bytes[GROUP_REQUEST..];
    result.fill(0);
    for (i, event) in host.events.iter().enumerate() {
        let event_words: Vec<u32> = match event {
            Event::ClockControl(_) => unreachable!("type 3/4 fixture"),
            Event::Manager(_, _) => unreachable!("type 3/4 fixture"),
            Event::ManagerContext(_, _) => unreachable!("type 3/4 fixture"),
            Event::NodeDelta(_, _, _) | Event::NodeStage(_, _) => unreachable!("type 3/4 fixture"),
            Event::Schedule(_, _, _, _) | Event::Release(_, _) => unreachable!("type 3/4 fixture"),
            Event::Coordinate(_, _) => unreachable!("type 3/4 fixture"),
            Event::SpatialSource(_) => unreachable!("type 3/4 fixture"),
            Event::Find(names) => std::iter::once(1)
                .chain(
                    names
                        .chunks_exact(4)
                        .map(|b| u32::from_le_bytes(b.try_into().unwrap())),
                )
                .collect(),
            Event::ClockIndex(group) => vec![2, *group],
            Event::Scene(scene) => vec![3, *scene],
            Event::Create(resource, context, id) => vec![4, *resource, context[0], context[1], *id],
            Event::ScenePosition(context, reference) => [5, context[0], context[1]]
                .into_iter()
                .chain(*reference)
                .collect(),
            Event::Position(id, p) => vec![6, *id, p[0], p[1], p[2]],
            Event::Transform(id, mode, p) => vec![7, *id, *mode, p[0], p[1], p[2], p[3]],
            Event::Matrix(id, mode, matrix) => [8, *id, *mode].into_iter().chain(*matrix).collect(),
        };
        for (j, word) in event_words.into_iter().enumerate() {
            result[(i * 19 + j) * 4..(i * 19 + j + 1) * 4].copy_from_slice(&word.to_le_bytes());
        }
    }
    result[608..612].copy_from_slice(&(host.events.len() as u32).to_le_bytes());
    result[612..616].copy_from_slice(&state.serial.to_le_bytes());
    result[616..632].copy_from_slice(&state.conditions);
    result[632..636].copy_from_slice(&u32::from(stack.status).to_le_bytes());
    result[636..640].copy_from_slice(&u32::from(stack.tags).to_le_bytes());
    result[640..720].copy_from_slice(&stack.st.concat());
    result[720..724].copy_from_slice(&mxcsr.to_le_bytes());
    result[724..728].copy_from_slice(&cell.to_le_bytes());
    0
}

#[test]
#[ignore = "requires the 32-bit control-effect-group.exe and GOG DLLs"]
fn groups_match_original() {
    let mut inputs = Vec::new();
    for kind in [3, 4] {
        for mode in 0..3 {
            for flags in [0, 0x2000_0000, 0x4000_0000, 0x9000_0000] {
                let mut words = group_input(kind, mode);
                words[0] = flags;
                words[1] = 1;
                words[2] = 0;
                inputs.push(group_packet(words));
                words[74] = 0;
                inputs.push(group_packet(words));
                words[31] = 1;
                inputs.push(group_packet(words));
            }
        }
    }
    for (i, (input, (_, expected))) in inputs.iter().zip(group_original(&inputs)).enumerate() {
        let mut actual = input.clone();
        run_group(&mut actual);
        assert_eq!(actual, expected, "case {i}");
    }
}

#[test]
#[ignore = "requires the 32-bit control-effect-group.exe and GOG DLLs"]
fn group_values_drive_node_and_point_selection() {
    let mut inputs = Vec::new();
    for kind in [3, 4] {
        for value in [1, 0x1234_5678, 0xffff_0001, u32::MAX] {
            for mode in 0..3 {
                let mut words = group_input(kind, mode);
                words[68] = value;
                words[77] = value;
                inputs.push(group_packet(words));
            }
        }
    }
    for (i, (input, (_, expected))) in inputs.iter().zip(group_original(&inputs)).enumerate() {
        let mut actual = input.clone();
        run_group(&mut actual);
        assert_eq!(actual, expected, "group value case {i}");
    }
}

#[test]
#[ignore = "requires the local first-attachment capture and 32-bit GOG oracle"]
fn captured_rows_match_original_with_controlled_scene() {
    let capture = std::env::var_os("FPARKAN_CONTROL_EFFECT_CAPTURE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join(
                "../../target/oracle/animesh-pose-20261226/initial/body-activation/activation-effects-20261226-135917-201/first-attachment.tsv",
            )
        });
    let text = std::fs::read_to_string(capture).expect("read captured effect rows");
    let rows: Vec<EffectRow> = text
        .lines()
        .filter_map(|line| line.strip_prefix("INITIAL_FX_ROW"))
        .map(|line| {
            let mut fields = line.split_ascii_whitespace();
            let row = std::array::from_fn(|_| {
                u32::from_str_radix(fields.next().expect("effect row word"), 16)
                    .expect("hex effect row word")
            });
            assert!(fields.next().is_none());
            row
        })
        .collect();
    assert_eq!(rows.len(), 8);
    let inputs: Vec<_> = rows
        .into_iter()
        .map(|row| {
            assert!(row[3] == 3 || row[3] == 4);
            let mut words = group_input(row[3], 0);
            words[..25].copy_from_slice(&row);
            group_packet(words)
        })
        .collect();
    for (i, (input, (_, expected))) in inputs.iter().zip(group_original(&inputs)).enumerate() {
        let mut actual = input.clone();
        run_group(&mut actual);
        assert_eq!(actual, expected, "captured row {i}");
    }
}

#[test]
#[ignore = "requires the 32-bit control-effect-group.exe and GOG DLLs"]
fn generated_groups_match_original() {
    use crate::property;
    use proptest::prelude::*;
    let word = || {
        prop_oneof![
            3 => prop::sample::select(vec![0, 0x8000_0000, 0x3f80_0000, 0xbf80_0000,
                1, 0x007f_ffff, 0x7f80_0000, 0x7fc0_1234, 0x7f80_0001]),
            5 => 0x3e80_0000_u32..0x4080_0000,
            1 => any::<u32>(),
        ]
    };
    property::compare(
        "Control.dll RVA 0x2800 types 3 and 4",
        property::seed(0x2800),
        512,
        (
            prop::sample::select(vec![3_u32, 4]),
            prop_oneof![Just(0), Just(0x2000_0000), Just(0x4000_0000), any::<u32>()],
            proptest::array::uniform3(any::<u32>()),
            proptest::array::uniform4(any::<u32>()),
            proptest::array::uniform4(any::<u32>()),
            proptest::array::uniform3(0_u32..3),
            proptest::array::uniform3(proptest::array::uniform3(word())),
            proptest::array::uniform3(proptest::array::uniform3(word())),
            0_u32..3,
        ),
        |(kind, flags, control, words_in, position, indices, positions, directions, mode)| {
            let mut words = group_input(kind, mode);
            words[0] = flags;
            words[1..3].copy_from_slice(&control[..2]);
            words[4..7].copy_from_slice(&indices);
            words[7] = control[2];
            words[25..29].copy_from_slice(&words_in);
            words[29] = words_in[0];
            words[30] = words_in[1];
            words[32] = words_in[2];
            words[33] = words_in[3];
            words[34..38].copy_from_slice(&position);
            for i in 0..3 {
                words[44 + 9 * i..47 + 9 * i].copy_from_slice(&positions[i]);
                words[47 + 9 * i..50 + 9 * i].copy_from_slice(&directions[i]);
            }
            group_packet(words)
        },
        group_original,
        run_group,
    );
}
