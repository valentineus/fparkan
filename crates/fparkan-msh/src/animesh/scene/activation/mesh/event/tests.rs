use super::*;
use fparkan_x87::X87Stack;
use std::collections::VecDeque;

mod live;

// The live capture establishes a non-null settings receiver without recording
// its address. This token preserves its identity across the call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Settings {
    Local(u32),
    Observed,
}

struct ReplayStep {
    call: Call,
    fp: Option<[u32; 4]>,
    cell: Option<u32>,
    advance_status: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Call {
    Primary(u32, MeshPrimaryQuery),
    Shade,
    StoreShade(Option<u32>),
    QueryShade(u32),
    Copy(u32, u32),
    Final([u32; 5]),
    Bounds,
    Refresh,
    Kind(u32),
    Enabled(u8),
    Allocate(u32, u32),
    StoreHandle(usize, u32),
    Flags(u32, u32, u32),
    Mode(u32, u32, u32),
    Direction(u32, u32, u32, [u32; 3]),
    FinishLight(u32, u32, u32),
    CreateSettings,
    Setting(Settings, u32),
    Cell(u32),
    Finish(u32, [u32; 3], [u32; 4], u32),
}

struct Host {
    calls: Vec<Call>,
    interfaces: [u32; 10],
    primary: Option<u32>,
    query_values: [Option<u32>; 8],
    shade: Option<u32>,
    shade_output: Option<u32>,
    scene_matrix: [u32; 16],
    root: [u32; 16],
    enabled: u8,
    manager: Option<u32>,
    handles: [u32; 8],
    allocated: [u32; 8],
    next_row: usize,
    kind: u32,
    settings: Option<Settings>,
    setting_output: Option<u32>,
    setting_eax: u32,
    final_eax: u32,
    finish_eax: u32,
    refresh_eax: u32,
    global: u32,
    mutate: bool,
    touch_fp: bool,
    callback_count: usize,
    fail_at: Option<usize>,
    replay: Option<VecDeque<ReplayStep>>,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            calls: vec![],
            interfaces: [0x22; 10],
            primary: Some(0x10),
            query_values: [
                Some(0x22),
                Some(2),
                Some(3),
                Some(4),
                Some(5),
                Some(6),
                Some(7),
                Some(8),
            ],
            shade: Some(0x33),
            shade_output: Some(0x44),
            scene_matrix: std::array::from_fn(|i| i as u32 + 10),
            root: [0; 16],
            enabled: 0x77,
            manager: Some(100),
            handles: [u32::MAX; 8],
            allocated: std::array::from_fn(|i| 1000 + i as u32),
            next_row: 0,
            kind: 4,
            settings: Some(Settings::Local(0x55)),
            setting_output: Some(1),
            setting_eax: 0x8765_4321,
            final_eax: 0x1234_5678,
            finish_eax: 0x9876_5432,
            refresh_eax: 0x1234,
            global: 0x66,
            mutate: false,
            touch_fp: false,
            callback_count: 0,
            fail_at: None,
            replay: None,
        }
    }
}

impl Host {
    fn replay_step(&mut self, call: &Call) -> Option<ReplayStep> {
        self.replay.as_mut().map(|steps| {
            let step = steps
                .pop_front()
                .expect("unexpected callback after capture end");
            assert_eq!(
                &step.call, call,
                "callback differs before replaying its measured state"
            );
            step
        })
    }

    fn direct(&mut self, call: Call) {
        if let Some(step) = self.replay_step(&call) {
            assert!(step.fp.is_none() && step.cell.is_none());
        }
        self.calls.push(call);
    }

    fn callback(
        &mut self,
        call: Call,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        if let Some(step) = self.replay_step(&call) {
            // The capture records CW/SW/TW/MXCSR, and selected Ngi cells.
            // It does not record the 80-bit register payload.
            if let Some([cw, sw, tw, mxcsr]) = step.fp {
                assert_eq!((cw, tw), (0x007f, 0xffff));
                if step.advance_status {
                    assert_eq!(
                        (u32::from(arithmetic.stack.tags), *arithmetic.mxcsr),
                        (tw, mxcsr)
                    );
                    arithmetic.stack.status = sw.try_into().unwrap();
                }
                assert_eq!(
                    [
                        0x007f,
                        u32::from(arithmetic.stack.status),
                        u32::from(arithmetic.stack.tags),
                        *arithmetic.mxcsr
                    ],
                    [cw, sw, tw, mxcsr],
                    "recorded FP state differs"
                );
            }
            if let Some(cell) = step.cell {
                assert_eq!(*arithmetic.cell, cell, "recorded Ngi cell differs");
            }
        }
        self.calls.push(call);
        let index = self.callback_count;
        self.callback_count += 1;
        if self.fail_at == Some(index) {
            return Err(MshError::InvalidGeometry("test callback failed".into()));
        }
        if self.touch_fp {
            *arithmetic.cell = arithmetic.cell.wrapping_add(1);
        }
        Ok(())
    }

    fn change_light_sources(&mut self, amount: u32) {
        if self.mutate {
            self.manager = self.manager.map(|m| m + 1);
            if self.next_row != 0 {
                self.handles[self.next_row - 1] += amount;
            }
        }
    }
}

impl MeshEvent4Host for Host {
    type Primary = u32;
    type Shade = u32;
    type Scene = u32;
    type LightManager = u32;
    type Settings = Settings;

    fn primary_slot_0(&self) -> Option<u32> {
        self.primary
    }
    fn query_primary(
        &mut self,
        slot: u32,
        query: MeshPrimaryQuery,
        a: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.callback(Call::Primary(slot, query), a)?;
        let i = ((query.offset() - 0x1c) / 4) as usize;
        if let Some(value) = self.query_values[i] {
            self.interfaces[i] = value;
        }
        if self.mutate {
            self.primary = Some(slot + 1);
        }
        Ok(())
    }
    fn get_shade(&mut self, a: &mut SceneArithmetic<'_>) -> Result<Option<u32>, MshError> {
        self.callback(Call::Shade, a)?;
        Ok(self.shade)
    }
    fn store_shade(&mut self, shade: Option<u32>) {
        self.direct(Call::StoreShade(shade));
        self.interfaces[8] = shade.unwrap_or(0);
    }
    fn query_shade_21(&mut self, shade: u32, a: &mut SceneArithmetic<'_>) -> Result<(), MshError> {
        self.callback(Call::QueryShade(shade), a)?;
        if let Some(value) = self.shade_output {
            self.interfaces[9] = value;
        }
        Ok(())
    }
    fn current_scene(&self) -> Option<u32> {
        (self.interfaces[0] != 0).then_some(self.interfaces[0])
    }
    fn copy_scene_matrix_20(
        &mut self,
        scene: u32,
        selector: u32,
        a: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.callback(Call::Copy(scene, selector), a)?;
        self.root = self.scene_matrix;
        Ok(())
    }
    fn final_5970(&mut self, key: &[u32; 5], a: &mut SceneArithmetic<'_>) -> Result<u32, MshError> {
        if self.replay.is_some() {
            assert_eq!(
                self.root, self.scene_matrix,
                "matrix copy must precede final slot"
            );
        }
        self.callback(Call::Final(*key), a)?;
        Ok(self.final_eax)
    }
    fn bounds_9510(&mut self, a: &mut SceneArithmetic<'_>) -> Result<(), MshError> {
        self.callback(Call::Bounds, a)
    }
    fn refresh_af10(&mut self, a: &mut SceneArithmetic<'_>) -> Result<u32, MshError> {
        self.callback(Call::Refresh, a)?;
        Ok(self.refresh_eax)
    }
    fn scene_kind_2c(&mut self, scene: u32, a: &mut SceneArithmetic<'_>) -> Result<u32, MshError> {
        self.callback(Call::Kind(scene), a)?;
        Ok(self.kind)
    }
    fn store_light_enabled_201(&mut self, enabled: u8) {
        self.direct(Call::Enabled(enabled));
        self.enabled = enabled;
    }
    fn current_light_manager(&self) -> Option<u32> {
        self.manager
    }
    fn allocate_light_30(
        &mut self,
        manager: u32,
        selector: u32,
        a: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        self.callback(Call::Allocate(manager, selector), a)?;
        let handle = self.allocated[self.next_row];
        self.next_row += 1;
        if self.mutate {
            self.manager = Some(manager + 1);
        }
        Ok(handle)
    }
    fn store_light_handle(&mut self, row: usize, handle: u32) {
        self.direct(Call::StoreHandle(row, handle));
        self.handles[row] = handle;
    }
    fn light_handle(&self, row: usize) -> u32 {
        self.handles[row]
    }
    fn light_flags_34(
        &mut self,
        manager: u32,
        handle: u32,
        flags: u32,
        a: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.callback(Call::Flags(manager, handle, flags), a)?;
        self.change_light_sources(10);
        Ok(())
    }
    fn light_mode_18(
        &mut self,
        manager: u32,
        handle: u32,
        mode: u32,
        a: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.callback(Call::Mode(manager, handle, mode), a)?;
        self.change_light_sources(20);
        Ok(())
    }
    fn light_direction_24(
        &mut self,
        manager: u32,
        handle: u32,
        mode: u32,
        direction: [u32; 3],
        a: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.callback(Call::Direction(manager, handle, mode, direction), a)?;
        self.change_light_sources(30);
        Ok(())
    }
    fn light_finish_48(
        &mut self,
        manager: u32,
        handle: u32,
        zero: u32,
        a: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.callback(Call::FinishLight(manager, handle, zero), a)?;
        self.change_light_sources(40);
        Ok(())
    }
    fn create_settings(
        &mut self,
        a: &mut SceneArithmetic<'_>,
    ) -> Result<Option<Settings>, MshError> {
        self.callback(Call::CreateSettings, a)?;
        Ok(self.settings)
    }
    fn read_setting_0c(
        &mut self,
        settings: Settings,
        selector: u32,
        output: &mut Option<u32>,
        a: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        self.callback(Call::Setting(settings, selector), a)?;
        if self.setting_output.is_some() {
            *output = self.setting_output;
        }
        Ok(self.setting_eax)
    }
    fn store_cell_225e8(&mut self, value: u32) {
        self.direct(Call::Cell(value));
        self.global = value;
    }
    fn finish_70(
        &mut self,
        mode: u32,
        direction: [u32; 3],
        color: [u32; 4],
        factor: u32,
        a: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        self.callback(Call::Finish(mode, direction, color, factor), a)?;
        Ok(self.finish_eax)
    }
}

fn run(payload: u32, host: &mut Host) -> (Result<u32, MshError>, u32) {
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let result = mesh_event_4_6fc0(
        payload,
        host,
        &mut SceneArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        },
    );
    assert_eq!(stack, X87Stack::EMPTY);
    assert_eq!(mxcsr, 0x1f80);
    (result, cell)
}

#[test]
fn zero_payload_queries_live_slots_copies_then_returns_final_eax() {
    let mut host = Host {
        mutate: true,
        touch_fp: true,
        ..Host::default()
    };
    host.query_values[2] = None;
    let (result, cell) = run(0, &mut host);
    assert_eq!(result.unwrap(), host.final_eax);
    assert_eq!(cell as usize, host.callback_count);
    assert_eq!(host.interfaces[2], 0x22);
    assert_eq!(host.root, host.scene_matrix);
    let mut expected = vec![];
    for (i, query) in [
        MeshPrimaryQuery::Q06,
        MeshPrimaryQuery::Q18,
        MeshPrimaryQuery::Q0d,
        MeshPrimaryQuery::Q0e,
        MeshPrimaryQuery::Q0a,
        MeshPrimaryQuery::Q16,
        MeshPrimaryQuery::Q204,
        MeshPrimaryQuery::Q13,
    ]
    .into_iter()
    .enumerate()
    {
        expected.push(Call::Primary(0x10 + i as u32, query));
        assert_eq!(query.offset(), 0x1c + 4 * i as u32);
        assert_eq!(query.id(), [6, 0x18, 0xd, 0xe, 0xa, 0x16, 0x204, 0x13][i]);
    }
    expected.extend([
        Call::Shade,
        Call::StoreShade(Some(0x33)),
        Call::QueryShade(0x33),
        Call::Copy(0x22, 2),
        Call::Final([0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX]),
    ]);
    assert_eq!(host.calls, expected);
}

#[test]
fn positive_payload_selects_lights_and_settings_by_output() {
    for kind in [0, 1, 2, 3, 4, 5, u32::MAX] {
        for output in [0, 1, u32::MAX] {
            let mut host = Host {
                kind,
                setting_output: Some(output),
                touch_fp: true,
                ..Host::default()
            };
            let (result, cell) = run(0x8000_0000, &mut host);
            assert_eq!(result.unwrap(), host.finish_eax);
            assert_eq!(cell as usize, host.callback_count);
            let enabled = matches!(kind, 2..=4);
            assert_eq!(host.enabled, u8::from(enabled));
            assert_eq!(host.global, if output == 0 { 2 } else { 1 });
            assert_eq!(
                &host.calls[..4],
                &[
                    Call::Bounds,
                    Call::Refresh,
                    Call::Kind(0x22),
                    Call::Enabled(u8::from(enabled))
                ]
            );
            assert_eq!(host.next_row, if enabled { 8 } else { 0 });
            assert_eq!(
                &host.calls[host.calls.len() - 4..],
                &[
                    Call::CreateSettings,
                    Call::Setting(Settings::Local(0x55), 0x0008_001e),
                    Call::Cell(if output == 0 { 2 } else { 1 }),
                    Call::Finish(
                        0,
                        [0xbf80_0000, 0x3f80_0000, 0xbf80_0000],
                        [0x3e80_0000, 0x3e80_0000, 0x3e80_0000, 0x3f80_0000],
                        0x3eb3_3333
                    ),
                ]
            );
        }
    }
}

#[test]
fn light_callbacks_reread_manager_and_handle() {
    let mut host = Host {
        mutate: true,
        ..Host::default()
    };
    run(1, &mut host).0.unwrap();
    let directions = [
        [0, 0xbf80_0000, 0],
        [0, 0x3f80_0000, 0],
        [0x3f80_0000, 0, 0],
        [0xbf80_0000, 0, 0],
        [0, 0, 0xbf80_0000],
        [0, 0, 0x3f80_0000],
        [0xbf80_0000, 0x3f80_0000, 0xbf80_0000],
        [0x3f80_0000, 0xbf80_0000, 0x3f80_0000],
    ];
    for row in 0..8 {
        let m = 100 + row as u32 * 5;
        let h = 1000 + row as u32;
        let mode = u32::from(row >= 6);
        let flags = if mode == 0 { 0x8000_0000 } else { 0x8400_0000 };
        let at = 4 + row * 6;
        assert_eq!(
            &host.calls[at..at + 6],
            &[
                Call::Allocate(m, 3),
                Call::StoreHandle(row, h),
                Call::Flags(m + 1, h, flags),
                Call::Mode(m + 2, h + 10, mode),
                Call::Direction(m + 3, h + 30, 0, directions[row]),
                Call::FinishLight(m + 4, h + 60, 0),
            ]
        );
        assert_eq!(host.handles[row], h + 100);
    }
}

#[test]
fn missing_receivers_and_outputs_leave_prior_writes_visible() {
    let mut host = Host {
        primary: None,
        ..Host::default()
    };
    assert!(format!("{:?}", run(0, &mut host).0).contains("7004"));
    let mut host = Host {
        shade: None,
        ..Host::default()
    };
    assert!(format!("{:?}", run(0, &mut host).0).contains("707a"));
    assert_eq!(host.calls.last(), Some(&Call::StoreShade(None)));
    let mut host = Host::default();
    host.query_values[0] = Some(0);
    assert!(format!("{:?}", run(0, &mut host).0).contains("708f"));
    let mut host = Host {
        manager: None,
        ..Host::default()
    };
    assert!(format!("{:?}", run(1, &mut host).0).contains("7108"));
    assert_eq!(host.enabled, 1);
    let mut host = Host {
        settings: None,
        ..Host::default()
    };
    assert!(format!("{:?}", run(1, &mut host).0).contains("71a1"));
    assert_eq!(host.next_row, 8);
    let mut host = Host {
        setting_output: None,
        ..Host::default()
    };
    assert!(format!("{:?}", run(1, &mut host).0).contains("71cf"));
    assert_eq!(host.global, 0x66);
    assert!(!matches!(host.calls.last(), Some(Call::Finish(..))));
    let mut host = Host {
        fail_at: Some(2),
        ..Host::default()
    };
    assert!(run(0, &mut host).0.is_err());
    assert_eq!(host.calls.len(), 3);
    assert_eq!(host.interfaces[0], 0x22);
}

#[test]
fn every_callback_failure_preserves_the_completed_prefix() {
    for payload in [0, 1] {
        let mut complete = Host::default();
        run(payload, &mut complete).0.unwrap();
        let callbacks: Vec<_> = complete
            .calls
            .iter()
            .enumerate()
            .filter(|(_, call)| {
                !matches!(
                    call,
                    Call::StoreShade(_) | Call::Enabled(_) | Call::StoreHandle(..) | Call::Cell(_)
                )
            })
            .map(|(i, _)| i)
            .collect();
        assert_eq!(callbacks.len(), complete.callback_count);
        for (callback, &last_call) in callbacks.iter().enumerate() {
            let mut host = Host {
                fail_at: Some(callback),
                ..Host::default()
            };
            assert!(run(payload, &mut host).0.is_err());
            assert_eq!(
                host.calls,
                complete.calls[..=last_call],
                "callback {callback}"
            );
            assert_eq!(host.callback_count, callback + 1);
        }
    }
}
