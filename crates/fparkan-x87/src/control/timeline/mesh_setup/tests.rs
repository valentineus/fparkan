use super::super::{initialize_tracks_219b0, TimelineTrack};
use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const WORDS: usize = 174;
const EAX: usize = WORDS - 1;
const BINDINGS: usize = 27;
const COUNTS: usize = 69;
const TRACKS: usize = 71;
const TRACE: usize = 101;
const SLOTS: usize = 3;

type Key = (usize, usize);

struct Host {
    scenario: u32,
    active: usize,
    count: u32,
    device_count: u32,
    bindings: [[TimelineBinding; SLOTS]; 2],
    endpoints: [[[u32; 2]; SLOTS]; 2],
    track_count: [usize; 2],
    tracks: [[TimelineTrack; SLOTS]; 2],
    wrap_high: [[u32; SLOTS]; 2],
    trace: [[u32; 6]; 12],
    trace_count: usize,
    flagged: bool,
    fail: Option<u32>,
}

impl Host {
    fn record(&mut self, event: [u32; 6]) -> Result<(), u32> {
        let kind = event[0];
        self.trace[self.trace_count] = event;
        self.trace_count += 1;
        if self.fail == Some(kind) {
            Err(kind)
        } else {
            Ok(())
        }
    }

    fn from_words(p: &[u32; WORDS]) -> Self {
        let bindings = std::array::from_fn(|bank| {
            std::array::from_fn(|i| {
                let at = BINDINGS + (bank * SLOTS + i) * 7;
                TimelineBinding {
                    node: p[at],
                    binding_flags: p[at + 1],
                    authored_flags: p[at + 2],
                    initial: p[at + 3],
                    rate: p[at + 4],
                }
            })
        });
        let endpoints = std::array::from_fn(|bank| {
            std::array::from_fn(|i| {
                let at = BINDINGS + (bank * SLOTS + i) * 7;
                [p[at + 5], p[at + 6]]
            })
        });
        let tracks = std::array::from_fn(|d| {
            std::array::from_fn(|i| {
                let at = TRACKS + (d * SLOTS + i) * 5;
                TimelineTrack {
                    binding: p[at],
                    current: p[at + 1],
                    previous: p[at + 2],
                    target: p[at + 3],
                    wrap: p[at + 4] as u8,
                }
            })
        });
        let wrap_high = std::array::from_fn(|d| {
            std::array::from_fn(|i| p[TRACKS + (d * SLOTS + i) * 5 + 4] & !0xff)
        });
        Self {
            scenario: p[0],
            active: p[1] as usize,
            count: p[2],
            device_count: p[3],
            bindings,
            endpoints,
            track_count: [p[COUNTS] as usize, p[COUNTS + 1] as usize],
            tracks,
            wrap_high,
            trace: [[0; 6]; 12],
            trace_count: 0,
            flagged: false,
            fail: None,
        }
    }

    fn write_words(&self, p: &mut [u32; WORDS]) {
        p[1] = self.active as u32;
        p[2] = self.count;
        p[3] = self.device_count;
        p[4] = self.trace_count as u32;
        for bank in 0..2 {
            for i in 0..SLOTS {
                let at = BINDINGS + (bank * SLOTS + i) * 7;
                let b = self.bindings[bank][i];
                p[at..at + 7].copy_from_slice(&[
                    b.node,
                    b.binding_flags,
                    b.authored_flags,
                    b.initial,
                    b.rate,
                    self.endpoints[bank][i][0],
                    self.endpoints[bank][i][1],
                ]);
            }
        }
        for d in 0..2 {
            for i in 0..SLOTS {
                let at = TRACKS + (d * SLOTS + i) * 5;
                let t = self.tracks[d][i];
                p[at..at + 5].copy_from_slice(&[
                    t.binding,
                    t.current,
                    t.previous,
                    t.target,
                    self.wrap_high[d][i] | u32::from(t.wrap),
                ]);
            }
        }
        for (dst, event) in p[TRACE..EAX].chunks_exact_mut(6).zip(self.trace) {
            dst.copy_from_slice(&event);
        }
    }
}

impl MeshSetupHost for Host {
    type Binding = Key;
    type Error = u32;

    fn binding_count(&self) -> u32 {
        self.count
    }
    fn binding_at(&self, position: u32) -> Option<(Key, &TimelineBinding)> {
        let key = (self.active, position as usize);
        Some((key, self.binding(key)?))
    }
    fn endpoints(&self, (bank, i): Key) -> Option<[u32; 2]> {
        self.endpoints.get(bank)?.get(i).copied()
    }
    fn binding(&self, (bank, i): Key) -> Option<&TimelineBinding> {
        self.bindings.get(bank)?.get(i)
    }
    fn binding_mut(&mut self, (bank, i): Key) -> Option<&mut TimelineBinding> {
        self.bindings.get_mut(bank)?.get_mut(i)
    }
    fn set_node_flags(
        &mut self,
        node: u32,
        mode: u32,
        mask: u32,
        _: &mut X87Stack,
    ) -> Result<(), u32> {
        self.record([1, node, mode, mask, 0, 0])?;
        if !self.flagged {
            self.flagged = true;
            if self.scenario & 1 != 0 {
                self.active = 1;
            }
            if self.scenario & 2 != 0 {
                self.endpoints[0][0][0] ^= 0x00800001;
                self.bindings[0][0].authored_flags ^= 3;
            }
            if self.scenario & 4 != 0 {
                self.count = (self.count + 1) % 4;
            }
            if self.scenario & 0x10 != 0 {
                self.device_count = (self.device_count + 1) % 3;
            }
        }
        Ok(())
    }
    fn set_node_endpoints(
        &mut self,
        node: u32,
        e: [[u32; 2]; 2],
        _: &mut X87Stack,
    ) -> Result<(), u32> {
        self.record([2, node, e[0][0], e[0][1], e[1][0], e[1][1]])?;
        if self.scenario & 8 != 0 {
            self.bindings[0][0].initial ^= 0x80000000;
            self.bindings[0][0].authored_flags ^= 3;
        }
        Ok(())
    }
    fn set_node_sample(
        &mut self,
        node: u32,
        phase: u32,
        weight: u32,
        _: &mut X87Stack,
    ) -> Result<(), u32> {
        self.record([3, node, phase, weight, 0, 0])
    }
    fn node_flags(&mut self, node: u32, _: &mut X87Stack) -> Result<u32, u32> {
        let flags = 0x20 | if node & 1 != 0 { 0x1000 } else { 0 };
        self.record([4, node, flags, 0, 0, 0])?;
        Ok(flags)
    }
    fn device_count(&self) -> u32 {
        self.device_count
    }
    fn initialize_device(&mut self, position: u32, stack: &mut X87Stack) -> Result<(), u32> {
        let d = position as usize;
        initialize_tracks_219b0(
            &self.bindings[self.active],
            &mut self.tracks[d][..self.track_count[d]],
            stack,
        )
        .map_err(|_| 0x219b0)
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), WORDS * 4);
    let mut p: [u32; WORDS] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()));
    let mut stack = X87Stack {
        status: p[5] as u16,
        tags: p[6] as u16,
        st: [[0; 10]; 8],
    };
    for (dst, word) in stack
        .st
        .as_flattened_mut()
        .chunks_exact_mut(4)
        .zip(&p[7..27])
    {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    let mut host = Host::from_words(&p);
    p[EAX] = setup_mesh_9950(&mut host, &mut stack).unwrap();
    host.write_words(&mut p);
    p[5] = u32::from(stack.status);
    p[6] = u32::from(stack.tags);
    for (dst, src) in p[7..27]
        .iter_mut()
        .zip(stack.st.as_flattened().chunks_exact(4))
    {
        *dst = u32::from_le_bytes(src.try_into().unwrap());
    }
    for (dst, word) in bytes.chunks_exact_mut(4).zip(p) {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_MESH_SETUP_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_mesh_init.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut cmd = Command::new(exe);
    cmd.arg(root.join("Control.dll"));
    oracle::standalone_results(cmd, WORDS * 4, WORDS * 4, inputs)
}

fn packet(scenario: u32, count: u32, devices: u32, phase: u32, salt: u32, live: bool) -> Vec<u8> {
    let mut p = [0u32; WORDS];
    p[0] = scenario;
    p[1] = (salt >> 31) & 1;
    p[2] = count;
    p[3] = devices;
    p[5] = if live { 0x3800 } else { 0 };
    p[6] = if live { 0x3fff } else { 0xffff };
    if live {
        p[7..10].copy_from_slice(&[0, 0x81234500, 0x3fff]);
    }
    let mut seed = salt | 1;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    for bank in 0..2 {
        for i in 0..SLOTS {
            let at = BINDINGS + (bank * SLOTS + i) * 7;
            let n = next();
            p[at..at + 7].copy_from_slice(&[
                (bank * SLOTS + i + 1) as u32,
                n & 0x104,
                (n >> 8) & 3,
                phase,
                next(),
                next(),
                next(),
            ]);
        }
    }
    for d in 0..2 {
        p[COUNTS + d] = next() % 4;
        for i in 0..SLOTS {
            let at = TRACKS + (d * SLOTS + i) * 5;
            p[at..at + 5].copy_from_slice(&[next() % 3, phase, next(), next(), next()]);
        }
    }
    p.into_iter().flat_map(u32::to_le_bytes).collect()
}

#[test]
fn callbacks_reload_the_latched_binding_and_next_table() {
    let input = packet(0x1b, 2, 0, 0x3f400000, 1, false);
    let words: [u32; WORDS] =
        std::array::from_fn(|i| u32::from_le_bytes(input[4 * i..4 * i + 4].try_into().unwrap()));
    let mut host = Host::from_words(&words);
    host.bindings[host.active][0].binding_flags &= !4;
    host.bindings[0][0].binding_flags &= !4;
    host.bindings[1][1].binding_flags |= 4;
    let mut stack = X87Stack::EMPTY;
    assert_eq!(setup_mesh_9950(&mut host, &mut stack), Ok(1));
    assert_eq!(host.active, 1);
    assert_eq!(host.trace[0][0], 1);
    assert_eq!(
        host.trace[1],
        [
            2,
            1,
            0xbf800000,
            0xbf800000,
            host.endpoints[0][0][0],
            host.endpoints[0][0][1]
        ]
    );
    assert_eq!(host.trace[2][0], 3);
    assert_eq!(host.trace[3][0], 4);
    assert_ne!(host.bindings[0][0].binding_flags & 0x100, 0);
    assert_eq!(host.trace[4][0], 4);
}

#[test]
fn provider_failure_keeps_prior_effects_and_stops() {
    let input = packet(1, 2, 1, 0x3f800000, 1, false);
    let words =
        std::array::from_fn(|i| u32::from_le_bytes(input[4 * i..4 * i + 4].try_into().unwrap()));
    let mut host = Host::from_words(&words);
    host.active = 0;
    host.bindings[0][0].binding_flags &= !4;
    host.fail = Some(2);
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        setup_mesh_9950(&mut host, &mut stack),
        Err(MeshSetupError::Callback {
            rva: 0x99b5,
            source: 2
        })
    );
    assert_eq!((host.active, host.trace_count), (1, 2));
}

fn authored_turret_packet() -> Vec<u8> {
    let mut bytes = packet(0, 1, 0, 0x3de38e39, 1, false);
    let mut put =
        |i: usize, value: u32| bytes[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
    put(1, 0);
    for (i, value) in [24, 0, 0, 0x3de38e39, 0x3f19999a, 0x41400000, 0x41600000]
        .into_iter()
        .enumerate()
    {
        put(BINDINGS + i, value);
    }
    bytes
}

#[test]
fn autodemo_authored_node_24() {
    let mut bytes = authored_turret_packet();
    run(&mut bytes);
    let word = |i: usize| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
    assert_eq!(word(4), 4);
    assert_eq!(
        (0..6).map(|i| word(TRACE + i)).collect::<Vec<_>>(),
        [1, 24, 0, 8, 0, 0]
    );
    assert_eq!(
        (0..6).map(|i| word(TRACE + 6 + i)).collect::<Vec<_>>(),
        [2, 24, 0xbf800000, 0xbf800000, 0x41400000, 0x41600000]
    );
    assert_eq!(
        (0..6).map(|i| word(TRACE + 12 + i)).collect::<Vec<_>>(),
        [3, 24, 0x3de38e39, 0x3f800000, 0, 0]
    );
    assert_eq!(
        (0..6).map(|i| word(TRACE + 18 + i)).collect::<Vec<_>>(),
        [4, 24, 0x20, 0, 0, 0]
    );
}

#[test]
#[ignore = "requires the x86 mesh setup oracle and GOG Control.dll"]
fn authored_turret_matches_original() {
    let inputs = vec![authored_turret_packet()];
    let (_, expected) = native(&inputs).remove(0);
    let mut actual = inputs[0].clone();
    assert_eq!(run(&mut actual), 0);
    assert_eq!(actual, expected);
}

#[test]
#[ignore = "requires the x86 mesh setup oracle and GOG Control.dll"]
fn matches_original_properties() {
    let word = prop_oneof![
        3 => any::<u32>(),
        5 => proptest::sample::select(vec![0, 0x80000000, 1, 0x80000001,
            0x3f000000, 0x3f800000, 0xbf800000, 0x7f800000, 0xff800000,
            0x7fc12345, 0x7f812345, 0xff854321])
    ];
    let strategy = (
        0_u32..32,
        0_u32..4,
        0_u32..3,
        word,
        any::<u32>(),
        any::<bool>(),
    );
    property::compare(
        "Control.dll RVA 0x9950",
        property::seed(0x9950),
        256,
        strategy,
        |(scenario, count, devices, phase, salt, live)| {
            packet(scenario, count, devices, phase, salt, live)
        },
        native,
        run,
    );
}
