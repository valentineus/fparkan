use std::collections::{BTreeMap, VecDeque};

use super::*;

const IMAGE: u32 = 0x1000_0000;
const OWNER: u32 = 0x2000_0000;
const HEAD: u32 = 0x2100_0000;
const GLOBAL: u32 = 0x2200_0000;
const PLAY: u32 = 0x2300_0000;
const LOBBY: u32 = 0x2400_0000;
const PLAY_TABLE: u32 = 0x2500_0000;
const LOBBY_TABLE: u32 = 0x2600_0000;

#[derive(Debug, PartialEq, Eq)]
enum Call {
    Service,
    Queue(u32, u32, u32, u32),
    Play(u32, u32, DirectPlayCall),
    Receive(u32, Option<u32>, u32, u32, u32, u32),
    Error(u32, i32, u32),
    Sleep(u32, u32),
    Free(u32, u32),
}

struct Host {
    words: BTreeMap<u32, u32>,
    calls: Vec<Call>,
    queues: VecDeque<(i32, u32, u32)>,
    receives: VecDeque<u32>,
    play_results: VecDeque<i32>,
    release_mutation: Option<u32>,
}

impl Host {
    fn new() -> Self {
        let mut words = BTreeMap::new();
        for (address, value) in [
            (OWNER, IMAGE + 0xe6d8),
            (OWNER + 0x20, 0x100),
            (OWNER + 0x383c, 0),
            (OWNER + 0x3840, u32::MAX),
            (OWNER + 0x3844, 0),
            (OWNER + 0x384c, HEAD),
            (OWNER + 0x3850, 0),
            (OWNER + 0x3854, 0),
            (OWNER + 0x3858, u32::MAX),
            (OWNER + 0x385c, 8),
            (OWNER + 0x3860, 0),
            (OWNER + 0x3960, 0),
            (OWNER + 0x3964, 42),
            (OWNER + 0x3968, 1),
            (OWNER + 0x39a8, 1),
            (OWNER + 0x39e8, LOBBY),
            (OWNER + 0x39ec, PLAY),
            (IMAGE + 0x2100c, GLOBAL),
            (IMAGE + 0x21010, 1),
            (GLOBAL, GLOBAL),
            (GLOBAL + 4, GLOBAL),
            (HEAD, HEAD),
            (HEAD + 4, HEAD),
            (PLAY, PLAY_TABLE),
            (LOBBY, LOBBY_TABLE),
        ] {
            words.insert(address, value);
        }
        for (slot, target) in [
            (0x0c, 0x4d40),
            (0x2c, 0x5fb0),
            (0x50, 0x6520),
            (0x54, 0x4eb0),
            (0x58, 0x6580),
            (0x68, 0x6d20),
            (0x70, 0x5a20),
        ] {
            words.insert(IMAGE + 0xe6d8 + slot, IMAGE + target);
        }
        for slot in [8, 0x10, 0x24, 0xc8, 0xcc] {
            words.insert(PLAY_TABLE + slot, 0x3000_0000 + slot);
            words.insert(LOBBY_TABLE + slot, 0x3100_0000 + slot);
        }
        Self {
            words,
            calls: Vec::new(),
            queues: VecDeque::new(),
            receives: VecDeque::new(),
            play_results: VecDeque::new(),
            release_mutation: None,
        }
    }

    fn word(&self, address: u32) -> u32 {
        *self
            .words
            .get(&address)
            .unwrap_or_else(|| panic!("unmapped {address:#x}"))
    }
    fn set(&mut self, address: u32, value: u32) {
        self.words.insert(address, value);
    }
}

impl InstanceMemory for Host {
    fn read_word(&mut self, address: u32, _rva: u32) -> u32 {
        self.word(address)
    }
    fn read_byte(&mut self, address: u32, _rva: u32) -> u8 {
        (self.word(address & !3) >> ((address & 3) * 8)) as u8
    }
    fn write_word(&mut self, address: u32, value: u32, _rva: u32) {
        self.set(address, value);
    }
    fn write_byte(&mut self, address: u32, value: u8, _rva: u32) {
        let shift = (address & 3) * 8;
        let word = (self.word(address & !3) & !(0xff << shift)) | (u32::from(value) << shift);
        self.set(address & !3, word);
    }
    fn allocate(&mut self, _size: u32, _rva: u32) -> u32 {
        panic!("unexpected allocation")
    }
    fn free(&mut self, address: u32, rva: u32) {
        self.calls.push(Call::Free(address, rva));
    }
}

impl NetworkShutdownHost for Host {
    fn read_interface_word(&mut self, address: u32, rva: u32) -> Result<u32, u32> {
        self.words.get(&address).copied().ok_or(rva)
    }

    fn get_message_queue(
        &mut self,
        interface: u32,
        target: u32,
        from: u32,
        to: u32,
        flags: u32,
        outputs: &mut QueueOutputs<'_>,
        _rva: u32,
    ) -> Result<i32, u32> {
        assert_eq!((interface, target), (PLAY, 0x3000_00c8));
        assert_eq!((from, to), (0, 0));
        self.calls.push(Call::Queue(interface, from, to, flags));
        let (result, count, size) = self.queues.pop_front().expect("queue result");
        outputs.write_first(self, count);
        outputs.write_second(self, size);
        Ok(result)
    }
    fn direct_play_call(
        &mut self,
        interface: u32,
        target: u32,
        call: DirectPlayCall,
        _rva: u32,
    ) -> Result<i32, u32> {
        self.calls.push(Call::Play(interface, target, call));
        if call == DirectPlayCall::Release && interface == PLAY {
            if let Some(value) = self.release_mutation.take() {
                self.set(OWNER + 0x39e8, value);
            }
        }
        Ok(self.play_results.pop_front().unwrap_or(0))
    }
    fn report_hresult(&mut self, message: u32, result: i32, rva: u32) -> Result<u32, u32> {
        self.calls.push(Call::Error(message, result, rva));
        Ok(0x1234_56ab)
    }
    fn sleep(&mut self, milliseconds: u32, rva: u32) -> Result<u32, u32> {
        self.calls.push(Call::Sleep(milliseconds, rva));
        Ok(0x1234_56ab)
    }
    fn service_messages(&mut self, _owner: u32, _rva: u32) -> Result<(), u32> {
        self.calls.push(Call::Service);
        Ok(())
    }
    fn receive_message(
        &mut self,
        _owner: u32,
        from: &mut Option<u32>,
        player: u32,
        buffer: u32,
        size: &mut u32,
        rva: u32,
    ) -> Result<u32, u32> {
        self.calls
            .push(Call::Receive(rva, *from, player, buffer, *size, OWNER));
        *from = Some(55);
        *size = 17;
        Ok(self.receives.pop_front().expect("receive result"))
    }
}

#[test]
fn inactive_query_leaves_both_outputs_untouched() {
    let mut h = Host::new();
    h.set(0x2700_0000, 77);
    let out = QueueOutputs::Memory {
        first: 0x2700_0000,
        second: 0x2700_0000,
    };
    assert_eq!(
        query_message_queue_6d20(&mut h, IMAGE, OWNER, 0, out, 0xaabb_ccdd),
        Ok(0xaabb_cc00)
    );
    assert_eq!(h.word(0x2700_0000), 77);
    assert!(h.calls.is_empty());
}

#[test]
fn active_query_flags_aliases_and_failure_reporting() {
    for (mode, flags, result, notify) in [(0, 2, 0, false), (1, 1, -1, false), (255, 1, -1, true)] {
        let mut h = Host::new();
        h.set(OWNER + 0x3858, 0);
        h.set(OWNER + 0x20, u32::from(notify) | 0x100);
        h.set(0x2700_0000, 77);
        h.queues.push_back((result, 2, 3));
        let out = QueueOutputs::Memory {
            first: 0x2700_0000,
            second: 0x2700_0000,
        };
        let eax = query_message_queue_6d20(&mut h, IMAGE, OWNER, mode, out, 0).unwrap();
        assert_eq!(eax as u8, u8::from(result >= 0));
        assert_eq!(h.word(0x2700_0000), 3);
        assert_eq!(h.calls[0], Call::Queue(PLAY, 0, 0, flags));
        assert_eq!(h.calls.len(), if result < 0 && !notify { 2 } else { 1 });
        if result < 0 && !notify {
            assert_eq!(h.calls[1], Call::Error(IMAGE + 0x11470, -1, 0x6d7e));
        }
    }
}

#[test]
fn null_interface_is_reported_after_output_clears() {
    let mut h = Host::new();
    h.set(OWNER + 0x3858, 0);
    h.set(OWNER + 0x39ec, 0);
    let mut first = Some(12);
    let mut second = Some(34);
    assert_eq!(
        query_message_queue_6d20(
            &mut h,
            IMAGE,
            OWNER,
            1,
            QueueOutputs::Locals {
                first: &mut first,
                second: &mut second
            },
            0
        ),
        Err(0x6d58)
    );
    assert_eq!((first, second), (Some(0), Some(0)));
}

#[test]
fn release_drains_cancels_destroys_closes_and_reloads_after_callback() {
    let mut h = Host::new();
    h.set(OWNER + 0x3858, 0);
    h.set(OWNER + 0x3960, 1);
    h.queues.extend([(0, 2, 50), (0, 0, 0)]);
    h.receives.extend([1, 0]);
    h.release_mutation = Some(0);
    assert_eq!(release_network_4d90(&mut h, IMAGE, OWNER), Ok(0));
    assert_eq!(
        h.calls,
        [
            Call::Service,
            Call::Play(
                PLAY,
                0x3000_00cc,
                DirectPlayCall::Cancel { first: 0, last: 0 }
            ),
            Call::Queue(PLAY, 0, 0, 1),
            Call::Queue(PLAY, 0, 0, 1),
            Call::Receive(
                0x4f1f,
                Some(0),
                OWNER + 0x3964,
                IMAGE + 0x19308,
                32000,
                OWNER
            ),
            Call::Receive(
                0x4f3d,
                Some(55),
                OWNER + 0x3964,
                IMAGE + 0x19308,
                32000,
                OWNER
            ),
            Call::Play(
                PLAY,
                0x3000_0024,
                DirectPlayCall::DestroyPlayer { player: 42 }
            ),
            Call::Sleep(1000, 0x4f5a),
            Call::Play(PLAY, 0x3000_0010, DirectPlayCall::Close),
            Call::Sleep(1000, 0x5fe9),
            Call::Play(PLAY, 0x3000_0008, DirectPlayCall::Release),
            Call::Free(HEAD, 0x4e8b),
            Call::Free(OWNER, 0x4e26),
        ]
    );
    assert_eq!(h.word(OWNER + 0x39ec), 0);
    assert_eq!(h.word(OWNER + 0x39e8), 0);
    assert_eq!(h.word(OWNER + 0x3858), u32::MAX);
    assert_eq!(h.word(OWNER + 0x3840), u32::MAX);
    assert_eq!(h.word(OWNER + 0x3964), 0);
}

#[test]
fn failed_destroy_still_sleeps_and_close_then_releases_both() {
    let mut h = Host::new();
    h.set(OWNER + 0x3858, 0);
    h.set(OWNER + 0x3960, 1);
    h.queues.push_back((-1, 0, 0));
    h.receives.push_back(0);
    h.play_results.extend([0, -1, -1, 0, 0]);
    assert_eq!(release_network_4d90(&mut h, IMAGE, OWNER), Ok(0));
    assert!(h.calls.contains(&Call::Error(IMAGE + 0x11470, -1, 0x6d7e)));
    assert!(h.calls.contains(&Call::Error(IMAGE + 0x113f8, -1, 0x6550)));
    assert!(h.calls.contains(&Call::Sleep(1000, 0x4f5a)));
    assert!(h.calls.contains(&Call::Sleep(1000, 0x5fe9)));
    assert_eq!(h.word(OWNER + 0x3960) & 0xff, 1);
    assert!(h
        .calls
        .contains(&Call::Play(LOBBY, 0x3100_0008, DirectPlayCall::Release)));
}

#[test]
fn null_queue_outputs_stop_at_the_original_write() {
    for (first, second, error, cleared) in [
        (0, 0x2700_0000, 0x6d41, false),
        (0x2700_0000, 0, 0x6d47, true),
    ] {
        let mut h = Host::new();
        h.set(OWNER + 0x3858, 0);
        h.set(0x2700_0000, 77);
        assert_eq!(
            query_message_queue_6d20(
                &mut h,
                IMAGE,
                OWNER,
                1,
                QueueOutputs::Memory { first, second },
                0
            ),
            Err(error)
        );
        assert_eq!(h.word(0x2700_0000), if cleared { 0 } else { 77 });
        assert!(h.calls.is_empty());
    }
    let mut h = Host::new();
    assert_eq!(
        query_message_queue_6d20(
            &mut h,
            IMAGE,
            OWNER,
            1,
            QueueOutputs::Memory {
                first: 0,
                second: 0
            },
            0x1234_5678
        ),
        Ok(0x1234_5600)
    );
}

#[test]
fn missing_interface_table_and_slot_stop_after_clearing_outputs() {
    for case in 0..5 {
        let mut h = Host::new();
        h.set(OWNER + 0x3858, 0);
        let expected = match case {
            0 => {
                h.words.remove(&PLAY);
                0x6d58
            }
            1 => {
                h.set(PLAY, 0);
                0x6d60
            }
            2 => {
                h.set(PLAY, 0xdead_0000);
                0x6d60
            }
            3 => {
                h.words.remove(&(PLAY_TABLE + 0xc8));
                0x6d60
            }
            4 => {
                h.set(PLAY_TABLE + 0xc8, 0);
                0x6d60
            }
            _ => unreachable!(),
        };
        let mut first = Some(12);
        let mut second = Some(34);
        assert_eq!(
            query_message_queue_6d20(
                &mut h,
                IMAGE,
                OWNER,
                1,
                QueueOutputs::Locals {
                    first: &mut first,
                    second: &mut second
                },
                0
            ),
            Err(expected)
        );
        assert_eq!((first, second), (Some(0), Some(0)));
        assert!(h.calls.is_empty());
    }
}

#[test]
fn missing_second_interface_preserves_first_release_and_stopped_state() {
    let mut h = Host::new();
    h.release_mutation = Some(0xdead_0000);
    assert_eq!(release_network_4d90(&mut h, IMAGE, OWNER), Err(0x4dbc));
    assert_eq!(h.word(OWNER + 0x39ec), 0);
    assert_eq!(h.word(OWNER + 0x39e8), 0xdead_0000);
    assert_eq!(h.word(OWNER + 0x3840), u32::MAX);
    assert!(h
        .calls
        .contains(&Call::Play(PLAY, 0x3000_0008, DirectPlayCall::Release)));
    assert!(!h.calls.iter().any(|call| matches!(call, Call::Free(_, _))));
}

#[test]
fn missing_cancel_interface_keeps_the_service_effect_and_skips_cleanup() {
    let mut h = Host::new();
    h.set(OWNER + 0x39ec, 0xdead_0000);
    h.set(OWNER + 0x3854, 19);
    assert_eq!(stop_network_4eb0(&mut h, IMAGE, OWNER), Err(0x4ec7));
    assert_eq!(h.calls, [Call::Service]);
    assert_eq!(h.word(OWNER + 0x3854), 19);
}
