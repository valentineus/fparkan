use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Call {
    Game,
    Context(u32),
    ProbeZ(u32),
    World,
    Probe(u32, GroundProbe, GroundHit, [u32; 16]),
    Byte(u32, u32),
    Create {
        resource: u32,
        matrix: [u32; 16],
        kind: u32,
        one: u32,
        outer: u32,
        argument: u32,
        flags: u32,
        joint: u32,
    },
    Clan(u32, u32, u32, u32),
}

struct Host {
    calls: Vec<Call>,
    z: u32,
    result: u32,
    hit_z: Option<u32>,
    bytes: [u8; 2],
    object: u32,
    mutate_probe: bool,
    mutate_create: bool,
    fail: Option<&'static str>,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            calls: Vec::new(),
            z: 0x42bd_0506,
            result: 1,
            hit_z: Some(0x8000_0000),
            bytes: [0, 0],
            object: 0x44,
            mutate_probe: false,
            mutate_create: false,
            fail: None,
        }
    }
}

impl Host {
    fn check(&self, name: &'static str) -> Result<(), &'static str> {
        if self.fail == Some(name) {
            Err(name)
        } else {
            Ok(())
        }
    }
}

impl PlacementHost for Host {
    type Game = u32;
    type Context = u32;
    type World = u32;
    type Resource = u32;
    type Error = &'static str;

    fn game_5ba60(&mut self) -> Result<u32, Self::Error> {
        self.calls.push(Call::Game);
        self.check("game")?;
        Ok(0x11)
    }

    fn context_1c(&mut self, game: u32) -> Result<u32, Self::Error> {
        self.calls.push(Call::Context(game));
        self.check("context")?;
        Ok(0x22)
    }

    fn probe_z_718_c(&mut self, context: u32) -> Result<u32, Self::Error> {
        self.calls.push(Call::ProbeZ(context));
        self.check("probe_z")?;
        Ok(self.z)
    }

    fn world_cd05e(&mut self) -> Result<u32, Self::Error> {
        self.calls.push(Call::World);
        self.check("world")?;
        Ok(0x33)
    }

    fn ground_probe(
        &mut self,
        world: u32,
        row: &mut PlacementRow,
        _: &mut X87Stack,
        request: &GroundProbe,
        hit: &mut GroundHit,
    ) -> Result<u32, Self::Error> {
        self.calls
            .push(Call::Probe(world, *request, *hit, row.matrix));
        self.check("probe")?;
        hit.tail[2] = self.hit_z;
        if self.mutate_probe {
            row.fields.identity_or_clan_raw = 7;
            row.matrix[11] = 0xdead_beef;
        }
        Ok(self.result)
    }

    fn game_byte(&mut self, game: u32, offset: u32) -> Result<u8, Self::Error> {
        self.calls.push(Call::Byte(game, offset));
        match offset {
            0xe4 => {
                self.check("byte_e4")?;
                Ok(self.bytes[0])
            }
            0xe5 => {
                self.check("byte_e5")?;
                Ok(self.bytes[1])
            }
            _ => panic!("unexpected game byte {offset:#x}"),
        }
    }

    fn create_object_from_scheme(&mut self, args: SchemeCreation<'_>) -> Result<u32, Self::Error> {
        self.calls.push(Call::Create {
            resource: args.resource,
            matrix: *args.matrix,
            kind: args.raw_after_resource,
            one: args.one,
            outer: args.outer,
            argument: args.argument,
            flags: args.flags,
            joint: args.identity_or_clan_raw,
        });
        self.check("create")?;
        if self.mutate_create {
            args.fields.raw_after_resource = 0xffff_fffe;
            args.fields.identity_or_clan_raw = 0x1234_5678;
            args.matrix[2] = 0xfeed_beef;
        }
        Ok(self.object)
    }

    fn update_clan(
        &mut self,
        context: u32,
        byte_offset: u32,
        one: u32,
        joint: u32,
    ) -> Result<(), Self::Error> {
        self.calls
            .push(Call::Clan(context, byte_offset, one, joint));
        self.check("clan")
    }
}

fn row() -> PlacementRow {
    PlacementRow {
        prefix: 0x1122_3344,
        matrix: std::array::from_fn(|i| 0x3f00_0000 + i as u32),
        fields: PlacementFields {
            opaque_44: [1, 2, 3],
            raw_after_resource: 3,
            identity_or_clan_raw: 5,
            opaque_58: 0x55,
            resource: 0x66,
            opaque_60: [7, 8, 9],
            argument: 0x77,
        },
    }
}

fn initial_hit() -> GroundHit {
    GroundHit {
        prefix: [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX],
        tail: [None; 4],
    }
}

#[test]
fn ground_probe_flags_and_result_branches() {
    for bits in 0..8 {
        let flags = [
            if bits & 1 != 0 { 0xff } else { 0 },
            if bits & 2 != 0 { 0x80 } else { 0 },
            if bits & 4 != 0 { 2 } else { 0 },
        ];
        for result in [0, 1, u32::MAX] {
            let mut host = Host {
                result,
                hit_z: Some(0x4040_0000),
                ..Host::default()
            };
            let mut stack = X87Stack::EMPTY;
            ground_height_a1470(&mut host, 0x22, &mut row(), &mut stack, [10, 20], flags).unwrap();
            let expected_filter = 2
                | if bits & 1 != 0 { 8 } else { 0 }
                | if bits & 2 != 0 { 0x400 } else { 0 }
                | if bits & 4 != 0 { 0x10 } else { 0 };
            let mut filter = [0; 8];
            filter[0] = expected_filter;
            assert_eq!(
                host.calls,
                [
                    Call::ProbeZ(0x22),
                    Call::World,
                    Call::Probe(
                        0x33,
                        GroundProbe {
                            kind: 2,
                            origin: [10, 20, host.z],
                            filter
                        },
                        initial_hit(),
                        row().matrix
                    ),
                ]
            );
            assert_eq!(stack.fstp_m32(), if result == 0 { 0 } else { 0x4040_0000 });
            assert_eq!(stack.tags, 0xffff);
        }
    }

    let mut host = Host {
        hit_z: None,
        ..Host::default()
    };
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        ground_height_a1470(&mut host, 0x22, &mut row(), &mut stack, [0; 2], [0; 3]),
        Err(PlacementError::MissingHitZ { rva: 0xa1518 })
    );
    let mut registers = [[0; 10]; 8];
    registers[7] = [0, 0, 0, 0, 0, 6, 5, 0xbd, 5, 0x40];
    assert_eq!(
        stack,
        X87Stack {
            status: 0,
            tags: 0xffff,
            st: registers,
        }
    );
}

#[test]
fn place_flags_calls_and_mutations_follow_the_native_order() {
    for e4 in [0, 0xff] {
        for e5 in [0, 0x80] {
            for joint in [u32::MAX, 5] {
                for update in [0, 0xff] {
                    let mut host = Host {
                        bytes: [e4, e5],
                        object: 0,
                        mutate_probe: true,
                        mutate_create: true,
                        ..Host::default()
                    };
                    let mut r = row();
                    r.fields.identity_or_clan_raw = joint;
                    let mut stack = X87Stack::EMPTY;
                    assert_eq!(
                        place_778d0(&mut host, &mut r, &mut stack, update, 0x88),
                        Ok(0)
                    );
                    let mut expected_matrix = row().matrix;
                    expected_matrix[11] = 0x3f80_0000;
                    let flags = if e4 == 0 { 4 } else { 0 } | if e5 == 0 { 8 } else { 0 };
                    assert!(matches!(
                        &host.calls[0..4],
                        [
                            Call::Game,
                            Call::Context(0x11),
                            Call::ProbeZ(0x22),
                            Call::World
                        ]
                    ));
                    assert!(matches!(&host.calls[4], Call::Probe(0x33, _, _, _)));
                    assert_eq!(host.calls[5], Call::Byte(0x11, 0xe4));
                    assert_eq!(host.calls[6], Call::Byte(0x11, 0xe5));
                    assert_eq!(
                        host.calls[7],
                        Call::Create {
                            resource: 0x66,
                            matrix: expected_matrix,
                            kind: 3,
                            one: 1,
                            outer: 0x88,
                            argument: 0x77,
                            flags,
                            joint: 7,
                        }
                    );
                    assert_eq!(host.calls.len(), if update == 0 { 8 } else { 9 });
                    if update != 0 {
                        assert_eq!(host.calls[8], Call::Clan(0x22, 0x6a4, 1, 0x1234_5678));
                    }
                    assert_eq!(r.matrix[2], 0xfeed_beef);
                    assert_eq!(r.matrix[11], 0x3f80_0000);
                }
            }
        }
    }
}

#[test]
fn flags_respect_the_original_joint_sentinel_and_game_bytes() {
    for (joint, bytes, flags) in [
        (u32::MAX, [0, 0], 8),
        (5, [0, 0], 12),
        (5, [0, 1], 4),
        (5, [1, 0], 8),
        (5, [1, 1], 0),
    ] {
        let mut host = Host {
            bytes,
            ..Host::default()
        };
        let mut r = row();
        r.fields.identity_or_clan_raw = joint;
        let mut stack = X87Stack::EMPTY;
        place_778d0(&mut host, &mut r, &mut stack, 0, 0).unwrap();
        match host.calls.last().unwrap() {
            Call::Create {
                flags: actual,
                joint: actual_joint,
                ..
            } => {
                assert_eq!((*actual, *actual_joint), (flags, joint));
            }
            other => panic!("unexpected final call {other:?}"),
        }
    }
}

#[test]
fn host_errors_stop_at_the_failing_operation() {
    for (operation, count) in [
        ("game", 1),
        ("context", 2),
        ("probe_z", 3),
        ("world", 4),
        ("probe", 5),
        ("byte_e4", 6),
        ("byte_e5", 7),
        ("create", 8),
        ("clan", 9),
    ] {
        let mut host = Host {
            fail: Some(operation),
            ..Host::default()
        };
        let mut r = row();
        let mut stack = X87Stack::EMPTY;
        assert_eq!(
            place_778d0(&mut host, &mut r, &mut stack, 1, 0),
            Err(PlacementError::Host(operation))
        );
        assert_eq!(host.calls.len(), count);
    }
}

const CAPTURE_TMA: [u32; 16] = [
    0xbf32_35bf,
    0x3f37_c929,
    0x8000_0000,
    0x43d1_0d35,
    0xbf37_c929,
    0xbf32_35bf,
    0,
    0x4433_5bb6,
    0x8000_0000,
    0,
    0x3f80_0000,
    0x4042_9ebe,
    0,
    0,
    0,
    0x3f80_0000,
];

#[test]
fn captured_autodemo_grounding_preserves_the_complete_matrix_and_x87() {
    let mut basis_stack = X87Stack::EMPTY;
    let matrix = crate::misload::placement::placement_matrix_01d80(
        &mut basis_stack,
        [0x43d1_0d35, 0x4433_5bb6, 0x4042_9ebe],
        [0, 0, 0xc015_cf8c],
    );
    assert_eq!(matrix, CAPTURE_TMA);
    let mut r = row();
    r.matrix = matrix;
    let mut host = Host::default();
    let mut stack = X87Stack {
        status: 0x0120,
        ..X87Stack::EMPTY
    };
    assert_eq!(
        place_778d0(&mut host, &mut r, &mut stack, 0, 0x88),
        Ok(0x44)
    );
    let mut grounded = CAPTURE_TMA;
    grounded[11] = 0x3f80_0000;
    assert_eq!(r.matrix, grounded);
    match &host.calls[4] {
        Call::Probe(0x33, request, hit, before) => {
            assert_eq!(*before, CAPTURE_TMA);
            assert_eq!(request.origin, [0x43d1_0d35, 0x4433_5bb6, 0x42bd_0506]);
            assert_eq!(request.kind, 2);
            assert_eq!(request.filter, [0xa, 0, 0, 0, 0, 0, 0, 0]);
            assert_eq!(*hit, initial_hit());
        }
        other => panic!("unexpected terrain call {other:?}"),
    }
    match &host.calls[7] {
        Call::Create { matrix, .. } => assert_eq!(*matrix, grounded),
        other => panic!("unexpected scheme call {other:?}"),
    }
    assert_eq!((stack.status, stack.tags), (0x0120, 0xffff));
}

#[test]
fn captured_ground_return_has_one_physical_x87_value() {
    let mut host = Host::default();
    let mut stack = X87Stack {
        status: 0x0120,
        ..X87Stack::EMPTY
    };
    ground_height_a1470(&mut host, 0x22, &mut row(), &mut stack, [1, 2], [1, 0, 0]).unwrap();
    // CDB reported TW=7ffd at this point. A single FLD from an empty
    // physical stack yields 7fff. The subsequent FSTP restores ffff.
    assert_eq!((stack.status, stack.tags), (0x3920, 0x7fff));
    stack.fadd_m32(0x3f80_0000);
    assert_eq!(stack.fstp_m32(), 0x3f80_0000);
    assert_eq!((stack.status, stack.tags), (0x0120, 0xffff));
}
