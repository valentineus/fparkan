use super::*;

mod live;

const REQUEST: usize = 61;
const RESPONSE: usize = 356;
const PACKET: usize = (REQUEST + RESPONSE) * 4;
const DEVICES: usize = 25;
const DEVICE_WORDS: usize = 12;
const REPLY: usize = REQUEST;
const FINAL_DEVICES: usize = REPLY + 8;
const TRACES: usize = FINAL_DEVICES + 3 * DEVICE_WORDS;
const TRACE_WORDS: usize = 13;
const MAX_TRACE: usize = 24;
const OFFSET: u32 = 4;
const POSE: u32 = 1;
const UPDATE: u32 = 2;
const FINISH: u32 = 3;
const THOUSAND: u32 = 0x447a_0000;
const RATE4: u32 = 0x4080_0000;
const NAN: u32 = 0x7fc0_4567;

#[derive(Clone, Copy)]
struct Device {
    state: TimelineScheduleState,
    binding: TimelineBinding,
    row: TimelineTrack,
    next_target: u32,
    ready_high: u32,
    wrap_high: u32,
    present: bool,
}

impl Device {
    fn decode(bytes: &[u8], at: usize, id: u32) -> Self {
        Self {
            state: TimelineScheduleState {
                clock: TimelineClock {
                    start_ms: word(bytes, at),
                    end_ms: word(bytes, at + 1),
                    inverse_ms: word(bytes, at + 2),
                },
                ready: word(bytes, at + 3) as u8,
            },
            binding: TimelineBinding {
                node: id,
                binding_flags: word(bytes, at + 4),
                authored_flags: word(bytes, at + 5),
                initial: 0,
                rate: word(bytes, at + 6),
            },
            row: TimelineTrack {
                binding: 0,
                current: word(bytes, at + 7),
                previous: word(bytes, at + 8),
                target: word(bytes, at + 9),
                wrap: word(bytes, at + 10) as u8,
            },
            next_target: word(bytes, at + 11),
            ready_high: word(bytes, at + 3) & 0xffff_ff00,
            wrap_high: word(bytes, at + 10) & 0xffff_ff00,
            present: true,
        }
    }

    fn words(self) -> [u32; DEVICE_WORDS] {
        [
            self.state.clock.start_ms,
            self.state.clock.end_ms,
            self.state.clock.inverse_ms,
            self.ready_high | u32::from(self.state.ready),
            self.binding.binding_flags,
            self.binding.authored_flags,
            self.binding.rate,
            self.row.current,
            self.row.previous,
            self.row.target,
            self.wrap_high | u32::from(self.row.wrap),
            self.next_target,
        ]
    }
}

struct Rig {
    mode: u32,
    times: [u32; 4],
    time_count: u32,
    tick: u32,
    now: u32,
    count: u32,
    publish: u32,
    slots: [u32; 3],
    policy: u32,
    mutation: [u32; 13],
    matching: u32,
    mutated: bool,
    devices: [Device; 3],
    updates: [u32; 3],
    trace: [[u32; TRACE_WORDS]; MAX_TRACE],
    trace_count: usize,
    #[cfg(test)]
    remove_after_pose: Option<u32>,
}

impl Rig {
    fn decode(bytes: &[u8]) -> Option<Self> {
        let mode = word(bytes, 0);
        let time_count = word(bytes, 1);
        let count = word(bytes, 6);
        let slots = std::array::from_fn(|i| word(bytes, 8 + i));
        let policy = word(bytes, 11);
        let mutation = std::array::from_fn(|i| word(bytes, 12 + i));
        let devices: [Device; 3] =
            std::array::from_fn(|i| Device::decode(bytes, DEVICES + DEVICE_WORDS * i, i as u32));
        if mode > 1
            || !(1..=4).contains(&time_count)
            || count > 3
            || slots.iter().any(|&id| id >= 3)
            || policy > 1
            || mutation[0] > FINISH
            || mutation[1] >= 3
            || mutation[3] & !0x7f != 0
            || mutation[9] > 3
            || mutation[10..13].iter().any(|&id| id >= 3)
            || devices
                .iter()
                .any(|d| d.binding.binding_flags > 1 || d.binding.authored_flags > 3)
        {
            return None;
        }
        let times = std::array::from_fn(|i| word(bytes, 2 + i));
        if policy == 1
            && (mode != 0
                || time_count != 4
                || times != [0x4d16_5d25, 0x4d16_5d2c, 0x4d16_5d32, 0x4d16_5d39]
                || count != 1
                || slots[0] != 0
                || mutation[0] != 0
                || devices[0].state.clock.start_ms != times[0]
                || devices[0].state.clock.end_ms != times[0]
                || devices[0].state.clock.inverse_ms != ONE
                || devices[0].state.ready != 1
                || devices[0].binding.binding_flags != 0
                || devices[0].binding.authored_flags != 0
                || devices[0].binding.rate != 0x4020_0000
                || devices[0].row.current != 0
                || devices[0].row.previous != 0
                || devices[0].row.target != 0
                || devices[0].row.wrap != 0)
        {
            return None;
        }
        Some(Self {
            mode,
            times,
            time_count,
            tick: 0,
            now: 0,
            count,
            publish: word(bytes, 7),
            slots,
            policy,
            mutation,
            matching: 0,
            mutated: false,
            devices,
            updates: [0; 3],
            trace: [[0; TRACE_WORDS]; MAX_TRACE],
            trace_count: 0,
            remove_after_pose: None,
        })
    }

    fn observe(&mut self, kind: u32, id: u32, arg: u32) {
        let d = self.devices[id as usize];
        assert!(self.trace_count < MAX_TRACE, "schedule trace overflow");
        self.trace[self.trace_count] = [
            self.tick,
            kind,
            id,
            arg,
            d.state.clock.start_ms,
            d.state.clock.end_ms,
            d.state.clock.inverse_ms,
            d.ready_high | u32::from(d.state.ready),
            d.row.current,
            d.row.previous,
            d.row.target,
            self.count,
            self.publish,
        ];
        self.trace_count += 1;
    }

    fn mutate(&mut self, kind: u32, id: u32) {
        if self.mutated || self.mutation[0] != kind || self.mutation[1] != id {
            return;
        }
        let occurrence = self.matching;
        self.matching += 1;
        if occurrence != self.mutation[2] {
            return;
        }
        self.mutated = true;
        let mask = self.mutation[3];
        let d = &mut self.devices[id as usize];
        if mask & 1 != 0 {
            d.state.clock.start_ms = self.mutation[4];
        }
        if mask & 2 != 0 {
            d.state.clock.end_ms = self.mutation[5];
        }
        if mask & 4 != 0 {
            d.state.clock.inverse_ms = self.mutation[6];
        }
        if mask & 8 != 0 {
            d.state.ready = self.mutation[7] as u8;
        }
        if mask & 16 != 0 {
            self.publish = self.mutation[8];
        }
        if mask & 32 != 0 {
            self.count = self.mutation[9];
        }
        if mask & 64 != 0 {
            self.slots.copy_from_slice(&self.mutation[10..13]);
        }
    }

    fn prepass(&mut self, stack: &mut X87Stack) {
        if self.policy == 1 {
            let d = &mut self.devices[0];
            d.row.set_target_2b370(HALF, stack);
            d.state
                .clock
                .extend_end_22120(&[d.binding], &[d.row], 0, ONE, stack)
                .unwrap();
            d.state.clock.update_inverse_221b0(stack);
        }
    }

    fn run(
        &mut self,
        stack: &mut X87Stack,
    ) -> Result<(), TimelineScheduleError<u32, TimelineError>> {
        self.prepass(stack);
        for tick in 0..self.time_count {
            self.tick = tick;
            self.now = self.times[tick as usize];
            if self.mode == 0 {
                schedule_2d260(self, self.now, stack)?;
            } else {
                sample_all_2dc50(self, self.now, stack)?;
            }
        }
        Ok(())
    }

    fn encode(&self, bytes: &mut [u8], stack: &X87Stack) {
        assert_eq!(stack.tags, X87Stack::EMPTY.tags);
        assert_eq!(stack.status & 0x3800, 0);
        for (i, value) in [
            self.trace_count as u32,
            u32::from(stack.status),
            0x007f,
            self.count,
            self.publish,
            self.slots[0],
            self.slots[1],
            self.slots[2],
        ]
        .into_iter()
        .enumerate()
        {
            put(bytes, REPLY + i, value);
        }
        for (id, d) in self.devices.iter().enumerate() {
            for (i, value) in d.words().into_iter().enumerate() {
                put(bytes, FINAL_DEVICES + DEVICE_WORDS * id + i, value);
            }
        }
        for (i, trace) in self.trace[..self.trace_count].iter().enumerate() {
            for (j, &value) in trace.iter().enumerate() {
                put(bytes, TRACES + TRACE_WORDS * i + j, value);
            }
        }
    }
}

impl TimelineScheduleOwner for Rig {
    type Device = u32;
    type Error = TimelineError;

    fn device_count(&self) -> u32 {
        self.count
    }

    fn device_at(&self, position: u32) -> Option<u32> {
        self.slots
            .get(position as usize)
            .copied()
            .filter(|&id| id < 3)
    }

    fn publish_after_update(&self) -> bool {
        self.publish != 0
    }

    fn device_state(&mut self, id: u32) -> Option<&mut TimelineScheduleState> {
        self.devices
            .get_mut(id as usize)
            .filter(|d| d.present)
            .map(|d| &mut d.state)
    }

    fn sample(&mut self, id: u32, now: u32, stack: &mut X87Stack) -> Result<(), TimelineError> {
        let d = self.devices[id as usize];
        let mut rows = [d.row];
        let mut calls = [None; 2];
        let mut count = 0;
        timeline_sample_21a30(d.state.clock, &[d.binding], &mut rows, now, stack, |call| {
            assert!(count < calls.len());
            calls[count] = Some(call);
            count += 1;
            0
        })?;
        self.devices[id as usize].row = rows[0];
        for call in calls[..count].iter().flatten() {
            match *call {
                TimelineCall::Offset => self.observe(OFFSET, id, 0),
                TimelineCall::Pose { phase, weight, .. } => {
                    assert_eq!(weight, ONE);
                    self.observe(POSE, id, phase);
                    self.mutate(POSE, id);
                    if self.remove_after_pose == Some(id) {
                        self.devices[id as usize].present = false;
                    }
                }
                _ => panic!("unexpected sampler callback"),
            }
        }
        Ok(())
    }

    fn update(&mut self, id: u32, elapsed: u32, stack: &mut X87Stack) -> Result<(), TimelineError> {
        self.observe(UPDATE, id, elapsed);
        let i = id as usize;
        let d = &mut self.devices[i];
        let target = if self.policy == 1 {
            match self.updates[i] {
                0 => 0x3f40_0000,
                1 => 0x3f60_0000,
                _ => panic!("unexpected authored replay update"),
            }
        } else {
            d.next_target
        };
        d.row.set_target_2b370(target, stack);
        if self.policy == 1 {
            d.state
                .clock
                .extend_end_22120(&[d.binding], &[d.row], 0, ONE, stack)?;
        } else {
            d.state.clock.end_ms = self.now;
        }
        self.updates[i] += 1;
        self.mutate(UPDATE, id);
        Ok(())
    }

    fn finish(&mut self, id: u32, now: u32, _: &mut X87Stack) -> Result<(), TimelineError> {
        self.observe(FINISH, id, now);
        self.mutate(FINISH, id);
        Ok(())
    }
}

fn run_schedule_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), PACKET);
    if let Some(mut rig) = Rig::decode(bytes) {
        let mut stack = X87Stack::EMPTY;
        rig.run(&mut stack).unwrap();
        rig.encode(bytes, &stack);
    } else {
        put(bytes, REPLY, u32::MAX);
    }
    0
}

#[derive(Clone, Copy)]
struct Case {
    mode: u32,
    times: [u32; 4],
    time_count: u32,
    count: u32,
    publish: u32,
    slots: [u32; 3],
    policy: u32,
    mutation: [u32; 13],
    devices: [[u32; DEVICE_WORDS]; 3],
}

fn bits(value: f32) -> u32 {
    value.to_bits()
}

fn device(start: u32, end: u32, inverse: u32, ready: u8) -> [u32; DEVICE_WORDS] {
    [
        start,
        end,
        inverse,
        0x1234_5600 | u32::from(ready),
        0,
        0,
        bits(10.0),
        0xdead_beef,
        0,
        HALF,
        0xcafe_ab00,
        0x3f40_0000,
    ]
}

fn base() -> Case {
    let d = device(THOUSAND, bits(1125.0), 0x3c03_126f, 1);
    Case {
        mode: 0,
        times: [bits(1062.5), 0, 0, 0],
        time_count: 1,
        count: 1,
        publish: 0,
        slots: [0, 1, 2],
        policy: 0,
        mutation: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2],
        devices: [d; 3],
    }
}

impl Case {
    fn packet(self) -> Vec<u8> {
        let mut bytes = vec![0xa5; PACKET];
        let header = [
            self.mode,
            self.time_count,
            self.times[0],
            self.times[1],
            self.times[2],
            self.times[3],
            self.count,
            self.publish,
            self.slots[0],
            self.slots[1],
            self.slots[2],
            self.policy,
        ];
        for (i, value) in header.into_iter().chain(self.mutation).enumerate() {
            put(&mut bytes, i, value);
        }
        for (id, d) in self.devices.into_iter().enumerate() {
            for (i, value) in d.into_iter().enumerate() {
                put(&mut bytes, DEVICES + DEVICE_WORDS * id + i, value);
            }
        }
        bytes
    }
}

fn run_case(case: Case) -> Rig {
    let bytes = case.packet();
    let mut rig = Rig::decode(&bytes).unwrap();
    let mut stack = X87Stack::EMPTY;
    rig.run(&mut stack).unwrap();
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);
    rig
}

fn actions(rig: &Rig) -> Vec<(u32, u32)> {
    rig.trace[..rig.trace_count]
        .iter()
        .map(|t| (t[1], t[2]))
        .collect()
}

fn fixed_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for (now, start, end, inverse, ready) in [
        (1062.5, 1000.0, 1125.0, 0x3c03_126f, 1), // before
        (1125.0, 1000.0, 1125.0, 0x3c03_126f, 1), // exact
        (1062.5, 1000.0, 1125.0, 0x3c03_126f, 0), // dirty
        (1025.0, 1000.0, 1000.0, ONE, 1),         // zero window
        (1000.0, 1000.0, 1125.0, 0x3c03_126f, 0), // dirty zero dt
        (1050.0, 1100.0, 1000.0, ONE, 0x80),      // reversed
    ] {
        let mut c = base();
        c.times[0] = bits(now);
        c.devices[0] = device(bits(start), bits(end), inverse, ready);
        cases.push(c);
    }
    for ready in [0, 0x80] {
        let mut c = base();
        c.devices[0] = device(THOUSAND, NAN, ONE, ready);
        cases.push(c);
    }
    for publish in [0, 1] {
        let mut c = base();
        c.times[0] = bits(1025.0);
        c.count = 2;
        c.publish = publish;
        c.devices[0] = device(THOUSAND, bits(1010.0), 0x3dcc_cccd, 1);
        c.devices[1] = device(THOUSAND, bits(1100.0), 0x3c23_d70a, 1);
        cases.push(c);
    }
    // Sampling changes both the physical slot and the count before Finish.
    for mode in [0, 1] {
        let mut c = base();
        c.mode = mode;
        c.devices[0][3] &= !0xff;
        c.mutation = [POSE, 0, 0, 32 | 64, 0, 0, 0, 0, 0, 0, 1, 1, 2];
        cases.push(c);
    }
    // A sample changes the window and ready byte before the elapsed calculation.
    let mut sample_mutation = base();
    sample_mutation.devices[0][3] &= !0xff;
    sample_mutation.mutation = [
        POSE,
        0,
        0,
        1 | 2 | 8 | 16,
        bits(1100.0),
        THOUSAND,
        0,
        0x80,
        1,
        0,
        0,
        1,
        2,
    ];
    cases.push(sample_mutation);
    // Update changes the clock, ready and publication flag. The scheduler
    // subsequently writes ready=1 and recomputes the inverse from that clock.
    let mut update_mutation = base();
    update_mutation.devices[0][3] &= !0xff;
    update_mutation.mutation = [
        UPDATE,
        0,
        0,
        1 | 2 | 4 | 8 | 16,
        THOUSAND,
        bits(1125.0),
        NAN,
        0x80,
        1,
        0,
        0,
        1,
        2,
    ];
    cases.push(update_mutation);
    let mut replay = base();
    replay.policy = 1;
    replay.time_count = 4;
    replay.times = [0x4d16_5d25, 0x4d16_5d2c, 0x4d16_5d32, 0x4d16_5d39];
    replay.devices[0] = device(replay.times[0], replay.times[0], ONE, 1);
    replay.devices[0][6] = 0x4020_0000;
    replay.devices[0][7] = 0;
    replay.devices[0][9] = 0;
    cases.push(replay);
    cases
}

#[test]
fn scheduler_fixed_branches_and_mutations() {
    let cases = fixed_cases();
    for index in [0, 1, 7] {
        assert_eq!(actions(&run_case(cases[index])), [(FINISH, 0)]);
    }
    for index in [2, 3, 4, 5, 6] {
        assert_eq!(
            actions(&run_case(cases[index])),
            [(OFFSET, 0), (POSE, 0), (UPDATE, 0), (FINISH, 0)]
        );
    }
    assert_eq!(run_case(cases[4]).trace[2][3], 0);
    assert_eq!(run_case(cases[5]).trace[2][3], bits(-100.0));
    for (index, expected) in [
        (
            8,
            vec![
                (OFFSET, 0),
                (POSE, 0),
                (UPDATE, 0),
                (FINISH, 0),
                (FINISH, 1),
            ],
        ),
        (
            9,
            vec![
                (OFFSET, 0),
                (POSE, 0),
                (UPDATE, 0),
                (OFFSET, 0),
                (POSE, 0),
                (FINISH, 0),
                (OFFSET, 1),
                (POSE, 1),
                (FINISH, 1),
            ],
        ),
        (10, vec![(OFFSET, 0), (POSE, 0), (UPDATE, 0), (FINISH, 0)]),
        (11, vec![(OFFSET, 0), (POSE, 0), (FINISH, 1)]),
    ] {
        assert_eq!(actions(&run_case(cases[index])), expected, "case {index}");
    }
    let sample = run_case(cases[12]);
    assert_eq!(sample.trace[2][3], bits(-100.0));
    assert_eq!(
        sample.trace[2][4..8],
        [THOUSAND, THOUSAND, 0x3c03_126f, 0x1234_5680]
    );
    assert_eq!(sample.devices[0].state.ready, 1);
    let update = run_case(cases[13]);
    assert_eq!(
        update.devices[0].state.clock,
        TimelineClock {
            start_ms: THOUSAND,
            end_ms: bits(1125.0),
            inverse_ms: 0x3c03_126f,
        }
    );
    assert_eq!(update.devices[0].state.ready, 1);
    assert_eq!(update.publish, 1);
    assert_eq!(
        actions(&update),
        [
            (OFFSET, 0),
            (POSE, 0),
            (UPDATE, 0),
            (OFFSET, 0),
            (POSE, 0),
            (FINISH, 0)
        ]
    );
}

#[test]
fn recorded_authored_weapon_updates_twice_on_tick_eleven() {
    let rig = run_case(*fixed_cases().last().unwrap());
    let updates: Vec<_> = rig.trace[..rig.trace_count]
        .iter()
        .filter(|t| t[1] == UPDATE)
        .collect();
    assert_eq!(updates.len(), 2);
    assert_eq!((updates[0][0], updates[0][3]), (3, 0x4350_0000));
    assert_eq!((updates[1][0], updates[1][3]), (3, 0x42c0_0000));
    assert_eq!(rig.devices[0].row.target, 0x3f60_0000);
    assert_eq!(rig.devices[0].state.clock.end_ms, 0x4d16_5d3b);
}

#[test]
fn missing_slots_devices_and_callback_errors_are_explicit() {
    let mut rig = Rig::decode(&base().packet()).unwrap();
    let mut stack = X87Stack::EMPTY;
    rig.slots[0] = u32::MAX;
    assert_eq!(
        schedule_2d260(&mut rig, THOUSAND, &mut stack),
        Err(TimelineScheduleError::MissingSlot { position: 0 })
    );
    rig.slots[0] = 0;
    rig.devices[0].present = false;
    assert_eq!(
        sample_all_2dc50(&mut rig, THOUSAND, &mut stack),
        Err(TimelineScheduleError::MissingDevice { device: 0 })
    );

    let mut c = base();
    c.devices[0][3] &= !0xff;
    let mut rig = Rig::decode(&c.packet()).unwrap();
    rig.remove_after_pose = Some(0);
    assert_eq!(
        schedule_2d260(&mut rig, c.times[0], &mut stack),
        Err(TimelineScheduleError::MissingDevice { device: 0 })
    );

    let mut rig = Rig::decode(&c.packet()).unwrap();
    rig.devices[0].row.binding = 2;
    assert_eq!(
        schedule_2d260(&mut rig, c.times[0], &mut stack),
        Err(TimelineScheduleError::Callback(
            TimelineError::MissingBinding { row: 0, binding: 2 }
        ))
    );
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use std::path::Path;
    use std::process::Command;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let exe = std::env::var_os("FPARKAN_CONTROL_SCHEDULE_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join("target/oracle/warbot-turret/control-schedule.exe"));
    let gog = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(Path::new(&gog).join("Control.dll"));
    crate::oracle::standalone_results(command, PACKET, PACKET, inputs)
}

#[test]
#[ignore = "requires GOG Control.dll and the standalone x86 scheduler oracle"]
fn scheduler_fixed_matches_original() {
    let inputs: Vec<_> = fixed_cases().into_iter().map(Case::packet).collect();
    for (case, (input, (code, expected))) in inputs.iter().zip(native(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run_schedule_packet(&mut actual), code, "case {case}");
        for i in 0..PACKET / 4 {
            assert_eq!(
                word(&actual, i),
                word(&expected, i),
                "case {case}, word {i}"
            );
        }
    }
}

fn time_bits() -> impl proptest::strategy::Strategy<Value = u32> {
    proptest::sample::select(vec![
        0,
        0x8000_0000,
        THOUSAND,
        bits(1010.0),
        bits(1025.0),
        bits(1050.0),
        bits(1100.0),
        bits(1125.0),
        NAN,
        0x7f80_1234,
    ])
}

fn phase_bits() -> impl proptest::strategy::Strategy<Value = u32> {
    proptest::sample::select(vec![
        0,
        0x3e00_0000,
        0x3e80_0000,
        HALF,
        0x3f40_0000,
        0x3f60_0000,
        ONE,
    ])
}

fn device_words() -> impl proptest::strategy::Strategy<Value = [u32; DEVICE_WORDS]> {
    use proptest::prelude::*;
    (
        time_bits(),
        time_bits(),
        proptest::sample::select(vec![ONE, 0x3dcc_cccd, 0x3c03_126f, NAN]),
        any::<u32>(),
        0_u32..=1,
        0_u32..=3,
        proptest::sample::select(vec![0, ONE, RATE4, bits(10.0)]),
        any::<u32>(),
        phase_bits(),
        phase_bits(),
        any::<u32>(),
        phase_bits(),
    )
        .prop_map(
            |(
                start,
                end,
                inverse,
                ready,
                flags,
                authored,
                rate,
                current,
                previous,
                target,
                wrap,
                next,
            )| {
                [
                    start,
                    end,
                    inverse,
                    (ready & 0xffffff00) | (ready % 3),
                    flags,
                    authored,
                    rate,
                    current,
                    previous,
                    target,
                    (wrap & 0xffffff00) | (wrap % 2),
                    next,
                ]
            },
        )
}

#[test]
#[ignore = "requires GOG Control.dll and the standalone x86 scheduler oracle"]
fn scheduler_generated_matches_original() {
    use crate::property;
    use proptest::prelude::*;

    let slots = proptest::array::uniform3(0_u32..=2);
    property::compare(
        "Control.dll RVA 0x2d260 + 0x2dc50",
        property::seed(0x2d260),
        1024,
        (
            (
                0_u32..=1,
                1_u32..=2,
                0_u32..=2,
                any::<bool>(),
                slots.clone(),
                0_usize..6,
                0_usize..6,
                proptest::array::uniform3(device_words()),
            ),
            (
                (0_u32..=3, 0_u32..=2, 0_u32..=1, 0_u32..=127),
                time_bits(),
                time_bits(),
                any::<u32>(),
                any::<u8>(),
                any::<bool>(),
                slots,
            ),
        ),
        |(
            (mode, ticks, count, publish, slots, a, b, devices),
            (mutation, start, end, inverse, ready, new_publish, new_slots),
        )| {
            let clocks = [
                THOUSAND,
                bits(1010.0),
                bits(1025.0),
                bits(1050.0),
                bits(1100.0),
                bits(1125.0),
            ];
            let count = if ticks == 2 { count % 2 } else { count };
            let new_count = if ticks == 2 {
                (new_slots[0] + count) % 2
            } else {
                (new_slots[0] + count) % 3
            };
            Case {
                mode,
                times: [clocks[a.min(b)], clocks[a.max(b)], 0, 0],
                time_count: ticks,
                count,
                publish: u32::from(publish),
                slots,
                policy: 0,
                devices,
                mutation: [
                    mutation.0,
                    mutation.1,
                    mutation.2,
                    mutation.3,
                    start,
                    end,
                    inverse,
                    u32::from(ready),
                    u32::from(new_publish),
                    new_count,
                    new_slots[0],
                    new_slots[1],
                    new_slots[2],
                ],
            }
            .packet()
        },
        native,
        run_schedule_packet,
    );
}
