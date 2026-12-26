use super::*;

mod native;

const DEVICE: u32 = 2;
const OWNER: u32 = 0x1300_0004;
const TARGET: [u32; 2] = [0x1400_0008, 7];
const MATRIX: [u32; 16] = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE];

#[derive(Debug, Eq, PartialEq)]
enum Event {
    Effect(u32),
    Mesh(u32, u32),
    Ray(u32),
    Queue,
    PlainQueue(u32, u32),
    Create(u32, u32),
    Scene,
    Interface(u32),
    Source(u32),
    Shooter(u32, u32),
    Device(u32, u32),
    Vector(u32),
    Velocity([u32; 3]),
    Direction([u32; 3]),
    Target([u32; 2]),
    SceneNode([u8; 8], u32, u32, [u32; 3]),
    Net([u32; 5]),
    Add(u32, u32),
    Selector(u32),
}

struct Host {
    clock: TimelineClock,
    tracks: [TimelineTrack; 2],
    bindings: [TimelineBinding; 2],
    states: [u32; 2],
    rounds: i32,
    name: [u8; 32],
    archive: [u8; 32],
    effect_group: i32,
    effect_keys: Vec<u32>,
    device_key: u32,
    speed: u32,
    sight_cpts: [u32; 2],
    sight_filter: u32,
    sight_minimum: u32,
    gate: u32,
    target_pair: [u32; 2],
    vector: [u32; 3],
    delay: u32,
    create: bool,
    interfaces: u8,
    events: Vec<Event>,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            clock: TimelineClock {
                start_ms: 0x447a_0000,
                end_ms: 0x447a_0000,
                inverse_ms: ONE,
            },
            tracks: [TimelineTrack {
                binding: 1,
                current: 0x3e80_0000,
                previous: 0x3e00_0000,
                target: ONE,
                wrap: 0,
            }; 2],
            bindings: [TimelineBinding {
                node: 12,
                binding_flags: 0,
                authored_flags: 0,
                initial: 0,
                rate: ONE,
            }; 2],
            states: [0xdead_beef, 0],
            rounds: 150,
            name: [0; 32],
            archive: [0; 32],
            effect_group: -1,
            effect_keys: Vec::new(),
            device_key: 13,
            speed: 0x4120_0000,
            sight_cpts: [u32::MAX; 2],
            sight_filter: 0xfff,
            sight_minimum: 0,
            gate: 0,
            target_pair: [0; 2],
            vector: [0; 3],
            delay: 0x4316_0000,
            create: true,
            interfaces: 0x0f,
            events: Vec::new(),
        }
    }
}

impl WeaponFireHost for Host {
    type Device = u32;
    type Owner = u32;
    type Queue = u32;
    type Object = u32;
    type Interface = u32;
    type Error = &'static str;

    fn weapon(&mut self, device: u32) -> Option<WeaponFireView<'_>> {
        (device == DEVICE).then_some(WeaponFireView {
            clock: &mut self.clock,
            tracks: &mut self.tracks,
            bindings: &self.bindings,
            row_states: &mut self.states,
            rounds: &mut self.rounds,
            muzzle_speed: self.speed,
            convergence_gate: self.gate,
            sight_cpts: self.sight_cpts,
            effect_group: self.effect_group,
            asset: ProjectileAsset {
                name: &self.name,
                archive: &self.archive,
            },
        })
    }
    fn owner(&self, device: u32) -> Result<u32, Self::Error> {
        (device == DEVICE).then_some(OWNER).ok_or("missing owner")
    }
    fn effect_group_key(&self, _: u32) -> Result<u32, Self::Error> {
        Ok(self.device_key)
    }
    fn effect_keys(&self, _: u32) -> Result<&[u32], Self::Error> {
        Ok(&self.effect_keys)
    }
    fn effect_2800(
        &mut self,
        _: u32,
        index: u32,
        _: &mut WeaponFireArithmetic<'_>,
    ) -> Result<(), Self::Error> {
        assert_eq!(self.states[1], 3);
        assert_eq!(self.tracks[1].target, HALF);
        self.events.push(Event::Effect(index));
        Ok(())
    }
    fn muzzle_cpt(&self, _: u32, binding: u32) -> Result<u32, Self::Error> {
        (binding == 1).then_some(15).ok_or("missing binding")
    }
    fn point(&self, _: u32, cpt: u32) -> Result<(CameraPoint, [u32; 3]), Self::Error> {
        let (node, position) = match cpt {
            15 => (34, [ONE, 0, 0]),
            12 => (30, [0; 3]),
            13 => (31, [0; 3]),
            _ => panic!("unexpected CPT {cpt}"),
        };
        Ok((
            CameraPoint {
                node,
                position,
                direction: [0, ONE, 0],
            },
            [ONE; 3],
        ))
    }
    fn point_matrix(
        &mut self,
        _: u32,
        node: u32,
        mode: u32,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<Option<[u32; 16]>, Self::Error> {
        self.events.push(Event::Mesh(node, mode));
        if node == 30 {
            self.sight_cpts[0] = 13;
        }
        if node == 31 {
            self.sight_filter = 0xabc;
        }
        Ok(Some(MATRIX))
    }
    fn sight_ray_filter(&self) -> Result<u32, Self::Error> {
        Ok(self.sight_filter)
    }
    fn sight_minimum_range(&self) -> Result<u32, Self::Error> {
        assert!(self.events.contains(&Event::Ray(0xabc)));
        Ok(self.sight_minimum)
    }
    fn sight_ray(
        &mut self,
        owner: u32,
        start: &[u32; 3],
        end: &[u32; 3],
        rect: &[u32; 4],
        hit: &mut [u32; 8],
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<i32, Self::Error> {
        assert_eq!(owner, OWNER);
        assert_eq!(*start, [0, 0x409f_fb00, 0]);
        assert_eq!(*end, [0, 0x4974_1c5f, 0]);
        self.events.push(Event::Ray(rect[0]));
        self.sight_minimum = 0x42c8_0000;
        hit[5..].copy_from_slice(&[0, 0x41a0_0000, 0]);
        Ok(1)
    }
    fn get_queue(&mut self, _: &mut WeaponFireArithmetic<'_>) -> Result<u32, Self::Error> {
        self.events.push(Event::Queue);
        Ok(10)
    }
    fn queue_30(
        &mut self,
        queue: u32,
        parent: u32,
        matrix: &[u32; 16],
        flags: u32,
        _: &mut WeaponFireArithmetic<'_>,
    ) -> Result<u32, Self::Error> {
        assert_eq!(queue, 10);
        assert_eq!(matrix[3], ONE);
        self.events.push(Event::PlainQueue(parent, flags));
        Ok(11)
    }
    fn create_object(
        &mut self,
        kind: u32,
        name: &[u8; 32],
        archive: &[u8; 32],
        token: u32,
        _: &mut WeaponFireArithmetic<'_>,
    ) -> Result<Option<u32>, Self::Error> {
        assert_eq!(name[0], b'W');
        assert_eq!(archive[0], b'B');
        self.events.push(Event::Create(kind, token));
        Ok(self.create.then_some(12))
    }
    fn shooter_scene_24(
        &mut self,
        owner: u32,
        _: &mut WeaponFireArithmetic<'_>,
    ) -> Result<u32, Self::Error> {
        self.events.push(Event::Scene);
        Ok(owner)
    }
    fn shooter_word_550(&self, _: u32) -> Result<u32, Self::Error> {
        Ok(77)
    }
    fn shooter_velocity_200(&self, _: u32) -> Result<[u32; 3], Self::Error> {
        Ok([ONE, 0, 0])
    }
    fn query_projectile(
        &mut self,
        projectile: u32,
        iid: u32,
        _: &mut WeaponFireArithmetic<'_>,
    ) -> Result<Option<u32>, Self::Error> {
        assert_eq!(projectile, 12);
        self.events.push(Event::Interface(iid));
        let bit = match iid {
            0x16 => 1,
            0x0a => 2,
            0x204 => 4,
            0x13 => 8,
            _ => unreachable!(),
        };
        if iid == 0x204 {
            // Model a provider changing the device's pair during QI, before the native pointer load.
            self.target_pair = TARGET;
        }
        Ok((self.interfaces & bit != 0).then_some(iid))
    }
    fn projectile_command(
        &mut self,
        interface: u32,
        command: ProjectileCommand<'_, u32>,
        _: &mut WeaponFireArithmetic<'_>,
    ) -> Result<(), Self::Error> {
        let (expected_iid, event) = match command {
            ProjectileCommand::Source28(word) => (0x16, Event::Source(word)),
            ProjectileCommand::ShooterProperty18 { selector, value } => {
                let event = Event::Shooter(selector, *value);
                *value = OWNER + 1;
                (0x16, event)
            }
            ProjectileCommand::DeviceProperty18 { selector, source } => {
                (0x16, Event::Device(selector, source))
            }
            ProjectileCommand::Velocity18(velocity) => (0x0a, Event::Velocity(velocity)),
            ProjectileCommand::Direction0c(direction) => (0x0a, Event::Direction(direction)),
            ProjectileCommand::Target40 { source } => {
                assert_eq!(source, DEVICE);
                (0x204, Event::Target(self.target_pair))
            }
            ProjectileCommand::Scene44 {
                pair,
                flags,
                mode,
                position,
            } => (0x13, Event::SceneNode(*pair, flags, mode, position)),
        };
        assert_eq!(interface, expected_iid);
        self.events.push(event);
        Ok(())
    }
    fn projectile_vector_14(
        &mut self,
        interface: u32,
        selector: u32,
        _: &mut WeaponFireArithmetic<'_>,
    ) -> Result<[u32; 3], Self::Error> {
        assert_eq!(interface, 0x16);
        self.events.push(Event::Vector(selector));
        Ok(self.vector)
    }
    fn get_net_player_num(
        &mut self,
        name: &[u8; 32],
        archive: &[u8; 32],
        arguments: [u32; 5],
        _: &mut WeaponFireArithmetic<'_>,
    ) -> Result<u32, Self::Error> {
        assert_eq!(name[0], b'W');
        assert_eq!(archive[0], b'B');
        self.events.push(Event::Net(arguments));
        Ok(19)
    }
    fn add_object_to_game(
        &mut self,
        projectile: u32,
        player: u32,
        _: &mut WeaponFireArithmetic<'_>,
    ) -> Result<(), Self::Error> {
        self.events.push(Event::Add(projectile, player));
        Ok(())
    }
    fn resource_value(
        &mut self,
        _: u32,
        selector: u32,
        arithmetic: &mut WeaponFireArithmetic<'_>,
    ) -> Result<(), Self::Error> {
        self.events.push(Event::Selector(selector));
        crate::control::resource_value_on_stack(
            arithmetic.stack,
            13,
            selector,
            &[0, 0, 0, 0, self.delay],
            ONE,
            |_, _, _, _| unreachable!("selector 4 reads an unmodified coefficient"),
        );
        Ok(())
    }
}

fn step(host: &mut Host) -> WeaponFireEax {
    let mut stack = X87Stack::EMPTY;
    advance_weapon_2a190(
        host,
        DEVICE,
        1,
        &mut WeaponFireArithmetic {
            stack: &mut stack,
            mxcsr: &mut 0x1f80,
            normalize_cell: &mut 0,
        },
    )
    .unwrap()
}

#[test]
fn lifecycle_keeps_selection_bound_to_its_row() {
    let mut host = Host::default();
    host.effect_keys = vec![10, 13, 13, 22];
    host.effect_group = 2;
    let other = host.tracks[0];
    for (state, target, al) in [(3, HALF, 0), (2, HALF, 0), (1, ONE, 0), (0, 0, 1)] {
        assert_eq!(step(&mut host).al(), al);
        assert_eq!(host.states, [0xdead_beef, state]);
        assert_eq!(host.tracks[1].target, target);
        assert_eq!(host.rounds, if state != 0 { 150 } else { 149 });
    }
    assert_eq!(host.tracks[0], other);
    assert_eq!(host.events, [Event::Effect(3), Event::Selector(4)]);
}

#[test]
fn projectile_receives_live_target_pair_after_physics_setup() {
    let mut host = Host::default();
    host.states[1] = 3;
    host.name[0] = b'W';
    host.archive[0] = b'B';
    host.sight_cpts = [16, 12];
    host.vector = [0, 0, ONE];
    let _ = step(&mut host);
    let pair = (OWNER + 1)
        .to_le_bytes()
        .into_iter()
        .chain([0; 4])
        .collect::<Vec<_>>();
    assert_eq!(
        host.events,
        [
            Event::Mesh(34, 2),
            Event::Mesh(30, 2),
            Event::Mesh(31, 2),
            Event::Ray(0xabc),
            Event::Queue,
            Event::PlainQueue(u32::MAX, 0),
            Event::Create(9, 11),
            Event::Scene,
            Event::Interface(0x16),
            Event::Source(77),
            Event::Shooter(0x7f, OWNER),
            Event::Device(0xb4, DEVICE),
            Event::Vector(0x20),
            Event::Interface(0x0a),
            Event::Velocity([ONE, 0, 0]),
            Event::Direction([0, 0, ONE]),
            Event::Interface(0x204),
            Event::Target(TARGET),
            Event::Interface(0x13),
            Event::SceneNode(pair.try_into().unwrap(), 0, 2, [ONE, 0, 0]),
            Event::Net([0, u32::MAX, 0, 0, 0]),
            Event::Add(12, 19),
            Event::Selector(4),
        ]
    );
}

#[test]
fn null_creation_and_missing_interfaces_still_extend_the_timer() {
    for create in [false, true] {
        let mut host = Host {
            create,
            interfaces: 0,
            ..Host::default()
        };
        host.states[1] = 3;
        host.name[0] = b'W';
        host.archive[0] = b'B';
        let _ = step(&mut host);
        assert_eq!(host.events.last(), Some(&Event::Selector(4)));
        assert_eq!(host.clock.end_ms, 1250.0_f32.to_bits());
        let expected = if create {
            &[
                Event::Scene,
                Event::Interface(0x16),
                Event::Interface(0x0a),
                Event::Interface(0x204),
                Event::Interface(0x13),
                Event::Net([0, u32::MAX, 0, 0, 0]),
                Event::Add(12, 19),
                Event::Selector(4),
            ][..]
        } else {
            &[Event::Selector(4)]
        };
        assert_eq!(&host.events[4..], expected);
    }
}
