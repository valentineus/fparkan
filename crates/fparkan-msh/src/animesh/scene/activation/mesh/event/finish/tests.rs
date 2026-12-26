use super::*;
use fparkan_x87::X87Stack;

#[derive(Default)]
struct Host {
    calls: Vec<(&'static str, u32)>,
    source: u32,
    binding: u32,
    world_field: u32,
    world: Option<u32>,
    object: Option<u32>,
    queue: Option<u32>,
    queued: Option<u32>,
    mutate_key: bool,
    write_binding: bool,
    query_result: u32,
    first: u32,
    second: u32,
    manager: Option<u32>,
    direction: [u32; 3],
    color: [u32; 4],
    events: Vec<(u32, u32, u32, [u32; 4], X87Stack)>,
    change: bool,
}

impl MeshBindingHost for Host {
    type World = u32;
    type WorldObject = u32;
    type Queue = u32;
    type QueuedObject = u32;
    fn mesh_identity(&self) -> u32 {
        0x1234
    }
    fn source_24(&self) -> u32 {
        self.source
    }
    fn store_204(&mut self, value: u32) {
        self.calls.push(("204", value));
        self.binding = value;
    }
    fn store_208(&mut self, value: u32) {
        self.calls.push(("208", value));
        self.world_field = value;
    }
    fn get_world(&mut self, _: &mut SceneArithmetic<'_>) -> Result<Option<u32>, MshError> {
        self.calls.push(("world", 0));
        Ok(self.world)
    }
    fn world_lookup_18(
        &mut self,
        world: u32,
        key: &mut [u32; 5],
        selector: u32,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        assert_eq!((world, selector), (10, 8));
        self.calls.push(("world lookup", key[0]));
        if self.mutate_key {
            key[0] = 0x1300ffff;
        }
        Ok(self.object)
    }
    fn world_word_74(&self, object: u32) -> Result<u32, MshError> {
        assert_eq!(object, 11);
        Ok(0x11223344)
    }
    fn get_queue(&mut self, _: &mut SceneArithmetic<'_>) -> Result<Option<u32>, MshError> {
        self.calls.push(("queue", 0));
        Ok(self.queue)
    }
    fn queue_lookup_2c(
        &mut self,
        queue: u32,
        key: u32,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        assert_eq!(queue, 12);
        self.calls.push(("queue lookup", key));
        Ok(self.queued)
    }
    fn query_0d(&mut self, object: u32, _: &mut SceneArithmetic<'_>) -> Result<u32, MshError> {
        self.calls.push(("query", object));
        if self.write_binding {
            self.binding = object;
        }
        Ok(self.query_result)
    }
}

impl MeshLightHost for Host {
    type Manager = u32;
    type Direction = ();
    type Color = ();
    fn first_handle(&self) -> u32 {
        self.first
    }
    fn second_handle(&self) -> u32 {
        self.second
    }
    fn light_manager(&self) -> Option<u32> {
        self.manager
    }
    fn direction_word(&self, _: (), index: usize) -> Option<u32> {
        self.direction.get(index).copied()
    }
    fn color_word(&self, _: (), index: usize) -> Option<u32> {
        self.color.get(index).copied()
    }
    fn direction_24(
        &mut self,
        _: u32,
        handle: u32,
        mode: u32,
        d: [u32; 3],
        a: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.events
            .push((0x24, handle, mode, [d[0], d[1], d[2], 0], *a.stack));
        if self.change && handle == 0x33 {
            self.first = 0x44;
        }
        if self.change && handle == 0x44 {
            self.second = 0x55;
        }
        Ok(())
    }
    fn color_0c(
        &mut self,
        _: u32,
        handle: u32,
        c: [u32; 4],
        a: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        self.events.push((0x0c, handle, 0, c, *a.stack));
        Ok(0xc0000000 | handle)
    }
}

fn arithmetic(f: impl FnOnce(&mut SceneArithmetic<'_>)) {
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0x3f800000;
    f(&mut SceneArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    });
    assert_eq!((mxcsr, cell), (0x1f80, 0x3f800000));
}

#[test]
fn binding_fallback_and_live_key() {
    for i in 0..5 {
        let mut host = Host {
            source: 0x217,
            ..Host::default()
        };
        let mut key = [1, 2, 3, 4, 5];
        key[i] = match i {
            0 => 0,
            1 => 0xfffffffe,
            _ => u32::MAX,
        };
        arithmetic(|a| assert_eq!(bind_mesh_5970(&mut host, &mut key, a).unwrap(), 0x1234));
        assert_eq!(host.calls, [("208", u32::MAX), ("204", 0x217)]);
    }
    for scenario in 0..3 {
        let mut host = Host {
            world: Some(10),
            object: Some(11),
            queue: Some(12),
            queued: (scenario != 2).then_some(13),
            mutate_key: scenario == 2,
            write_binding: scenario == 0,
            query_result: if scenario == 0 { 0x1357000d } else { 0 },
            binding: 0xbad,
            ..Host::default()
        };
        let mut key = [1, 2, 3, 4, 5];
        arithmetic(|a| {
            assert_eq!(
                bind_mesh_5970(&mut host, &mut key, a).unwrap(),
                if scenario == 0 { 0x1357000d } else { 0 }
            )
        });
        assert_eq!(host.world_field, 0x11223344);
        assert_eq!(host.binding, if scenario == 0 { 13 } else { 0xbad });
        assert!(host
            .calls
            .contains(&("queue lookup", if scenario == 2 { 0x1300ffff } else { 1 })));
    }
}

mod packet;

#[test]
#[ignore = "requires the x86 AniMesh mesh event finish oracle and GOG DLLs"]
fn binding_cases_match_original() {
    let output = packet::binding_oracle();
    let mut expected = String::new();
    for scenario in 0..3 {
        let mut host = Host {
            world: Some(10),
            object: Some(11),
            queue: Some(12),
            queued: (scenario != 2).then_some(13),
            mutate_key: scenario == 2,
            write_binding: scenario == 0,
            query_result: if scenario == 0 { 0x1357_000d } else { 0 },
            binding: 0xbad,
            ..Host::default()
        };
        let mut key = [0x1300_0000, 2, 0, 0, 0];
        let mut result = 0;
        arithmetic(|a| result = bind_mesh_5970(&mut host, &mut key, a).unwrap());
        let calls = if host.queued.is_some() {
            "18,0c,14,02,08,0d"
        } else {
            "18,0c,14,02,08"
        };
        use std::fmt::Write as _;
        writeln!(expected,
            "scenario={scenario} eax={result:08x} updated_binding={} world_derived={:08x} key0={:08x} calls={calls}",
            u32::from(host.binding != 0xbad), host.world_field, key[0]).unwrap();
    }
    assert_eq!(output.replace("\r\n", "\n"), expected);
}

#[test]
fn lights_reread_handles_and_scale_only_the_second() {
    let mut host = Host {
        first: 0x33,
        second: 0x44,
        manager: Some(1),
        change: true,
        direction: [0, 0x80000000, 0x7f800001],
        color: [0x3e800000, 0x80000000, 1, 0x3f800000],
        ..Host::default()
    };
    arithmetic(|a| {
        assert_eq!(
            light_mesh_5a00(&mut host, 4, (), (), 0x3eb33333, a).unwrap(),
            0xc0000055
        );
        assert_eq!(host.events[0].3, [0, 0x80000000, 0x7f800001, 0]);
        assert_eq!(
            (host.events[1].1, host.events[2].1, host.events[3].1),
            (0x44, 0x44, 0x55)
        );
        assert_eq!(host.events[2].3[..3], [0x80000000, 0, 0xffc00001]);
        assert_eq!(host.events[3].3, [0x3db33333, 0x80000000, 0, 0x3eb33333]);
    });
}

#[test]
fn lights_return_the_last_called_slot_for_each_handle_combination() {
    for first in [u32::MAX, 0x33] {
        for second in [u32::MAX, 0x44] {
            let mut host = Host {
                first,
                second,
                manager: Some(1),
                direction: [0x3f80_0000, 0x8000_0000, 0x7f80_0001],
                color: [0x3f80_0000, 0x8000_0000, 1, 0x3f80_0000],
                ..Host::default()
            };
            let expected = if second != u32::MAX {
                0xc000_0044
            } else if first != u32::MAX {
                0xc000_0033
            } else {
                u32::MAX
            };
            arithmetic(|a| {
                assert_eq!(
                    light_mesh_5a00(&mut host, 7, (), (), 0x4000_0000, a).unwrap(),
                    expected
                );
            });
            assert_eq!(
                host.events.len(),
                2 * usize::from(first != u32::MAX) + 2 * usize::from(second != u32::MAX)
            );
            if first != u32::MAX {
                assert_eq!(host.events[0].3[..3], host.direction);
                assert_eq!(host.events[1].3, host.color);
            }
            if second != u32::MAX {
                let at = 2 * usize::from(first != u32::MAX);
                assert_eq!(host.events[at].3[..3], [0xbf80_0000, 0, 0xffc0_0001]);
                assert_eq!(
                    host.events[at + 1].3,
                    [0x4000_0000, 0x8000_0000, 2, 0x4000_0000]
                );
            }
        }
    }
}
