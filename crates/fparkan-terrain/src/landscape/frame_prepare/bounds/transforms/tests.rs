use super::*;
use std::collections::BTreeMap;

const IMAGE: u32 = 0x1000_0000;
const GLOBAL: u32 = IMAGE + 0x640f8;
const RECORD: u32 = 0x2000_0000;
const MATRIX: u32 = 0x3000_0000;
const TABLE: u32 = 0x4000_0000;
const DST: u32 = 0x5000_0000;
const SRC: u32 = 0x6000_0000;
const SCALE: u32 = 0x7000_0000;

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Read(u32, u32),
    Call(FastProcCall),
}

struct Host {
    words: BTreeMap<u32, u32>,
    events: Vec<Event>,
    result: Result<u32, LightError>,
}

impl Host {
    fn new() -> Self {
        Self {
            words: BTreeMap::from([
                (RECORD, MATRIX),
                (GLOBAL, TABLE),
                (TABLE + 0x80, 0x1001_cbf0),
                (TABLE + 0xa0, 0x1001_cd70),
            ]),
            events: Vec::new(),
            result: Ok(0x1234_5678),
        }
    }
}

impl FastProcHost for Host {
    fn read_word(&mut self, address: u32, rva: u32) -> Result<u32, LightError> {
        self.events.push(Event::Read(address, rva));
        self.words
            .get(&address)
            .copied()
            .ok_or(LightError::Read { rva, address })
    }

    fn call_fast(&mut self, call: FastProcCall) -> Result<u32, LightError> {
        self.events.push(Event::Call(call));
        self.words.insert(DST, 0xdead_beef);
        self.result.clone()
    }
}

#[test]
fn transform_uses_live_slot_and_returns_the_callback_eax() {
    let mut host = Host::new();
    for (target, eax) in [(0x1001_cbf0, 0x1234_5678), (0x8765_4321, u32::MAX)] {
        host.words.insert(TABLE + 0x80, target);
        host.result = Ok(eax);
        host.events.clear();
        assert_eq!(
            transform_578f0(&mut host, IMAGE, DST, RECORD, SRC, 6),
            Ok(eax)
        );
        assert_eq!(
            host.events,
            [
                Event::Read(RECORD, 0x578fc),
                Event::Read(GLOBAL, 0x578ff),
                Event::Read(TABLE + 0x80, 0x5790b),
                Event::Call(FastProcCall {
                    slot: 0x80,
                    target,
                    ecx: DST,
                    edx: MATRIX,
                    stack: FastProcStack::Transform {
                        source: SRC,
                        stride: 0xc,
                        count: 6,
                    },
                }),
            ]
        );
        assert_eq!(host.words[&DST], 0xdead_beef);
    }
}

#[test]
fn local_passes_the_scale_pointer_without_reading_it() {
    let mut host = Host::new();
    assert_eq!(
        transform_57920(&mut host, IMAGE, DST, RECORD, SCALE, SRC, 0),
        Ok(0x1234_5678)
    );
    assert_eq!(
        host.events,
        [
            Event::Read(RECORD, 0x57939),
            Event::Read(GLOBAL, 0x5793b),
            Event::Read(TABLE + 0xa0, 0x57940),
            Event::Call(FastProcCall {
                slot: 0xa0,
                target: 0x1001_cd70,
                ecx: DST,
                edx: MATRIX,
                stack: FastProcStack::Local {
                    scale: SCALE,
                    source: SRC,
                    stride: 0xc,
                    count: 0,
                },
            }),
        ]
    );
}

#[test]
fn reads_stop_at_the_first_fault_in_native_order() {
    for local in [false, true] {
        let slot = if local { 0xa0 } else { 0x80 };
        let rvas = if local {
            [0x57939, 0x5793b, 0x57940]
        } else {
            [0x578fc, 0x578ff, 0x5790b]
        };
        let addresses = [RECORD, GLOBAL, TABLE + slot];
        for fault in 0..3 {
            let mut host = Host::new();
            host.words.remove(&addresses[fault]);
            let result = if local {
                transform_57920(&mut host, IMAGE, DST, RECORD, SCALE, SRC, 6)
            } else {
                transform_578f0(&mut host, IMAGE, DST, RECORD, SRC, 6)
            };
            assert_eq!(
                result,
                Err(LightError::Read {
                    rva: rvas[fault],
                    address: addresses[fault],
                })
            );
            let expected: Vec<_> = (0..=fault)
                .map(|i| Event::Read(addresses[i], rvas[i]))
                .collect();
            assert_eq!(host.events, expected);
            assert!(!host.words.contains_key(&DST));
        }
    }
}

#[test]
fn callback_errors_keep_the_callback_side_effects() {
    let mut host = Host::new();
    let error = LightError::MissingBinding {
        rva: 0x57940,
        receiver: TABLE,
        slot: 0xa0,
    };
    host.result = Err(error.clone());
    assert_eq!(
        transform_57920(&mut host, IMAGE, DST, RECORD, SCALE, SRC, 6),
        Err(error)
    );
    assert_eq!(host.words[&DST], 0xdead_beef);
}
