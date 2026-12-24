use super::*;
use crate::ngi32::construct::DISABLE_DSOUND;
use std::cell::RefCell;
use std::panic::{catch_unwind, AssertUnwindSafe};

const GUID_PTR: u32 = 0x32001000;
const GUID: [u32; 4] = [0xae145808, 0x31415926, 0x56fe098a, 0x01000200];
const DEVICE: u32 = 0x32002000;
const DESKTOP: u32 = 0x11223897;
const MEMORY_OUT: u32 = 0x32003000;
const BUFFERS_OUT: u32 = 0x32003004;

struct CapturedSound<'a> {
    trace: &'a RefCell<Vec<u32>>,
    context: u32,
    foreground: u32,
    device: u32,
    guid: u32,
    caps: [u32; 24],
    stage: u32,
    success: u32,
}

impl CapturedSound<'_> {
    fn result(&self, stage: u32) -> u32 {
        if self.stage == stage {
            0x80000000 | stage
        } else {
            self.success
        }
    }
}

impl SoundCom for CapturedSound<'_> {
    fn direct_sound_enumerate_a(
        &mut self,
        callback: u32,
        context: u32,
        each: &mut EnumSound<'_, Self>,
    ) -> u32 {
        assert_eq!((callback, context), (0x1000c230, 0));
        assert_eq!(self.context, 0);
        self.trace.borrow_mut().push(0x10);
        for (guid, values) in [
            (0, [5, 9, 0xe, 0x14d, 0x309, 0x1111]),
            (GUID_PTR, [5, 0xa, 0xb, 0, 0, 0x2222]),
            (0, [5, 0xa, 0, 1, 1, 0x3333]),
        ] {
            self.guid = guid;
            self.caps = capture_caps(values);
            assert_eq!(each(self, guid, &GUID, context), 1);
        }
        0x80431111
    }

    fn direct_sound_create(&mut self, guid: u32, out: &mut u32, outer: u32) -> u32 {
        assert_eq!((guid, *out, outer), (self.guid, 0, 0));
        self.trace.borrow_mut().push(0x11);
        *out = self.device;
        self.result(1)
    }

    fn get_foreground_window(&mut self) -> u32 {
        assert_eq!(self.context, 0);
        self.trace.borrow_mut().push(0x12);
        self.foreground
    }

    fn get_desktop_window(&mut self) -> u32 {
        assert_eq!((self.context, self.foreground), (0, 0));
        self.trace.borrow_mut().push(0x13);
        DESKTOP
    }

    fn sound_set_cooperative_level(&mut self, this: u32, window: u32, level: u32) -> u32 {
        let expected_window = match (self.context, self.foreground) {
            (0, 0) => DESKTOP,
            (0, foreground) => foreground,
            (window, _) => window,
        };
        assert_eq!((this, window, level), (self.device, expected_window, 1));
        self.trace.borrow_mut().extend([0x14, window]);
        self.result(2)
    }

    fn sound_get_caps(&mut self, this: u32, caps: &mut [u32; 24]) -> u32 {
        assert_eq!(this, self.device);
        assert_eq!(caps[0], 0x60);
        assert_eq!(caps[1..], [0; 23]);
        self.trace.borrow_mut().push(0x15);
        *caps = self.caps;
        self.result(3)
    }

    fn sound_release(&mut self, this: u32) -> u32 {
        assert_eq!(this, self.device);
        self.trace.borrow_mut().push(0x16);
        0xbad
    }
}

fn capture_caps([mix, buffers, flags, lo, hi, ram]: [u32; 6]) -> [u32; 24] {
    let mut caps = std::array::from_fn(|j| 0xdfe00000 + j as u32);
    caps[0] = 0x60;
    caps[1] = flags;
    caps[2] = lo;
    caps[3] = hi;
    caps[5] = mix;
    caps[11] = buffers;
    caps[17] = ram;
    caps
}

fn initial_sound(mix: u32, buffers: u32, flags: u32) -> Sound {
    Sound {
        mix_36e30: mix,
        buffers_36e34: buffers,
        min_36e38: 0x400,
        max_36e3c: 0x499,
        guid_3a4a0: [0x51, 0x52, 0x53, 0x54],
        singleton_3a580: 0,
        selected_3a584: 0x55,
        memory_3a588: 0x99,
        flags_3a58c: flags,
        mode_3a590: 0x88,
    }
}

fn initial_globals() -> Globals {
    Globals {
        hresult: 0x32143210,
        driver_ptr: 0x32100004,
        draw: 0x32100008,
        device: 0x3210000c,
        window: 0x32100010,
    }
}

fn initial_data(enumerate: bool) -> CtorData {
    let mut data = CtorData {
        direct_sound: [0x32101000, if enumerate { 0x32101004 } else { 0 }],
        ..CtorData::default()
    };
    data.dispatch[DISABLE_DSOUND] = 0x55555555;
    data
}

fn report(words: &[u32]) -> (Sound, Globals, Vec<u32>) {
    let expected_sound = Sound {
        mix_36e30: words[0],
        buffers_36e34: words[1],
        min_36e38: words[2],
        max_36e3c: words[3],
        guid_3a4a0: words[4..8].try_into().unwrap(),
        singleton_3a580: 0,
        selected_3a584: words[8],
        memory_3a588: words[9],
        flags_3a58c: words[10],
        mode_3a590: words[11],
    };
    let expected_globals = Globals {
        hresult: words[12],
        ..initial_globals()
    };
    assert_eq!(words.len(), 14 + words[13] as usize);
    (expected_sound, expected_globals, words[14..].to_vec())
}

fn check_enum_case(words: &[u32], index: usize) {
    let [mix, buffers, x, y, flags, lo, hi, ram, mode, window, stage, eax] =
        words[..12].try_into().unwrap();
    let mut sound = initial_sound(mix, buffers, 0x44);
    let data = initial_data(false);
    let globals = initial_globals();
    let trace = RefCell::new(Vec::new());
    let context = if window == 0 { 0x2233 } else { 0 };
    let guid = if mode & 1 != 0 { GUID_PTR } else { 0 };
    let mut com = CapturedSound {
        trace: &trace,
        context,
        foreground: if window == 2 { 0 } else { 0x6677 },
        device: DEVICE,
        guid,
        caps: capture_caps([x, y, flags, lo, hi, ram]),
        stage,
        success: if mode & 2 != 0 { 0x7fffffff } else { 0 },
    };
    let actual = enum_sound_c230(&mut com, &data, &mut sound, guid, &GUID, context);
    let (expected_sound, expected_globals, expected_trace) = report(&words[12..]);
    assert_eq!(actual, eax, "E row {index} EAX");
    assert_eq!(sound, expected_sound, "E row {index} sound");
    assert_eq!(globals, expected_globals, "E row {index} globals");
    assert_eq!(trace.into_inner(), expected_trace, "E row {index} calls");
    assert_eq!(data.dispatch[DISABLE_DSOUND], 0x55555555);
}

fn check_caps_case(words: &[u32], index: usize) {
    let [mode, outputs, stage, eax, expected_x, expected_y] = words[..6].try_into().unwrap();
    let mut sound = initial_sound(0, 0, if mode & 1 != 0 { 0x700 } else { 0 });
    let data = initial_data(mode & 2 != 0);
    let mut globals = initial_globals();
    let trace = RefCell::new(Vec::new());
    let mut com = CapturedSound {
        trace: &trace,
        context: 0,
        foreground: 0,
        device: DEVICE,
        guid: 0,
        caps: [0; 24],
        stage,
        success: 0,
    };
    let (memory, buffers) = match outputs {
        0 => (0, 0),
        1 => (MEMORY_OUT, 0),
        2 => (0, BUFFERS_OUT),
        3 => (MEMORY_OUT, BUFFERS_OUT),
        4 => (MEMORY_OUT, MEMORY_OUT),
        _ => panic!("unexpected output mode {outputs}"),
    };
    let mut x = 0x7ffff401;
    let mut y = 0x7ffff402;
    let result = sound_caps_c390(
        &mut com,
        &data,
        &mut sound,
        &mut globals,
        memory,
        buffers,
        |addr, value| {
            match addr {
                MEMORY_OUT => x = value,
                BUFFERS_OUT => y = value,
                _ => panic!("unexpected store at {addr:#x}"),
            }
            trace.borrow_mut().extend([0x17, addr, value]);
        },
    );
    let (expected_sound, expected_globals, mut expected_trace) = report(&words[6..]);
    if memory != 0 {
        expected_trace.extend([0x17, memory, expected_sound.memory_3a588]);
    }
    if buffers != 0 {
        expected_trace.extend([0x17, buffers, expected_sound.buffers_36e34]);
    }
    assert_eq!(result, eax, "Q row {index} EAX");
    assert_eq!((x, y), (expected_x, expected_y), "Q row {index} outputs");
    assert_eq!(sound, expected_sound, "Q row {index} sound");
    assert_eq!(globals, expected_globals, "Q row {index} globals");
    assert_eq!(
        trace.into_inner(),
        expected_trace,
        "Q row {index} calls and stores"
    );
    assert_eq!(data.dispatch[DISABLE_DSOUND], 0x55555555);
}

// GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
// RVAs 0xc230 and 0xc390. s7m17-devices.cpp/.log.
fn check_vectors(text: &str) -> ([usize; 2], Option<usize>) {
    let mut counts = [0; 2];
    let mut reported = None;
    for (index, line) in text
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.is_empty())
    {
        let mut parts = line.split_whitespace();
        let kind = parts.next().unwrap();
        assert!(reported.is_none());
        if kind == "OK" {
            reported = Some(parts.next().unwrap().parse().unwrap());
            assert!(parts.next().is_none());
            continue;
        }
        let words: Vec<_> = parts
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        match kind {
            "E" => {
                check_enum_case(&words, index);
                counts[0] += 1;
            }
            "Q" => {
                check_caps_case(&words, index);
                counts[1] += 1;
            }
            _ => panic!("unexpected row {index}: {line}"),
        }
    }
    (counts, reported)
}

#[test]
fn sound_devices_match_original_vectors() {
    assert_eq!(check_vectors(SMALL), ([14, 12], None));
}

#[test]
#[ignore = "requires the original GOG Ngi32 sound-device vector table"]
fn sound_devices_match_original_full() {
    let path = std::env::var_os("FPARKAN_S7M17_DEVICES").expect("FPARKAN_S7M17_DEVICES");
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(check_vectors(&text), ([3744, 80], Some(3824)));
}

#[test]
fn sound_enum_device_uses_captured_signed_ties() {
    // AutoDemo, s7m15-origin-20261224-065731/native.log, SCREATEX / ENUMDS.
    let trace = RefCell::new(Vec::new());
    let mut caps = [0; 24];
    caps[..8].copy_from_slice(&[0x60, 0xf1f, 0x64, 0x30d40, 1, 1, 1, 1]);
    let mut com = CapturedSound {
        trace: &trace,
        context: 0x023805b8,
        foreground: 0,
        device: 0x03291380,
        guid: 0,
        caps,
        stage: 0,
        success: 0,
    };
    let mut sound = Sound::default();
    assert_eq!(
        sound,
        Sound {
            mix_36e30: 0xffffffff,
            buffers_36e34: 0xffffffff,
            min_36e38: 100,
            max_36e3c: 100000,
            guid_3a4a0: [0; 4],
            singleton_3a580: 0,
            selected_3a584: 0,
            memory_3a588: 0,
            flags_3a58c: 0,
            mode_3a590: 0,
        }
    );
    let data = CtorData {
        direct_sound: [0x6eed1bd0, 0x6eed1d30],
        ..CtorData::default()
    };
    let expected = Sound {
        mix_36e30: 1,
        buffers_36e34: 0,
        min_36e38: 100,
        max_36e3c: 200000,
        guid_3a4a0: [0; 4],
        singleton_3a580: 0,
        selected_3a584: 0,
        memory_3a588: 0,
        flags_3a58c: 0x10032,
        mode_3a590: 0,
    };
    for (guid, words) in [
        (0, [0; 4]),
        (0x03290b40, [0xc91cb750, 0x4e1bb33b, 0x17c52f80, 0x11dc2b55]),
        (0x03290860, [0x09989917, 0x4c638196, 0x694e28a4, 0xa441a01f]),
        (0x03290ec8, [0xf2d839e4, 0x4e336619, 0x25936f85, 0x2b0e3611]),
    ] {
        com.guid = guid;
        assert_eq!(
            enum_sound_c230(&mut com, &data, &mut sound, guid, &words, 0x023805b8),
            1
        );
        assert_eq!(sound, expected);
    }
    assert_eq!(
        trace.into_inner(),
        [0x11, 0x14, 0x023805b8, 0x15, 0x16].repeat(4)
    );
}

#[test]
fn sound_enum_rejects_missing_create_and_null_success() {
    let trace = RefCell::new(Vec::new());
    let mut com = CapturedSound {
        trace: &trace,
        context: 0,
        foreground: 0,
        device: 0,
        guid: 0,
        caps: [0; 24],
        stage: 0,
        success: 0,
    };
    let mut sound = Sound::default();
    let initial = sound;
    for (data, rva, events) in [
        (CtorData::default(), "0xc248", &[][..]),
        (initial_data(false), "0xc272", &[0x11, 0x12, 0x13][..]),
    ] {
        trace.borrow_mut().clear();
        let error = catch_unwind(AssertUnwindSafe(|| {
            enum_sound_c230(&mut com, &data, &mut sound, 0, &GUID, 0);
        }))
        .unwrap_err();
        let message = error
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| error.downcast_ref::<&str>().copied())
            .unwrap();
        assert!(message.contains(rva), "{message}");
        assert_eq!(sound, initial);
        assert_eq!(*trace.borrow(), events);
    }
}

// Selected literal E and Q rows covering the native decisions and boundary order.
const SMALL: &str = r#"E ffffffff ffffffff 1 0 0 0 0 0 0 0 0 1 00000001 00000000 00000064 000186a0 00000051 00000052 00000053 00000054 00000000 00000000 00010000 00000088 32143210 5 11 14 2233 15 16
E ffffffff ffffffff 1 0 0 0 0 0 0 0 1 1 ffffffff ffffffff 00000400 00000499 00000051 00000052 00000053 00000054 00000055 00000099 00000044 00000088 32143210 1 11
E ffffffff ffffffff 1 0 0 0 0 0 0 1 2 1 ffffffff ffffffff 00000400 00000499 00000051 00000052 00000053 00000054 00000055 00000099 00000044 00000088 32143210 5 11 12 14 6677 16
E ffffffff ffffffff 1 0 0 0 0 0 0 2 3 1 ffffffff ffffffff 00000400 00000499 00000051 00000052 00000053 00000054 00000055 00000099 00000044 00000088 32143210 7 11 12 13 14 11223897 15 16
E ffffffff ffffffff 1 0 f1f 64 30d40 0 3 1 0 1 00000001 00000000 00000064 00030d40 ae145808 31415926 56fe098a 01000200 1003a4a0 00000000 00010032 00000088 32143210 6 11 12 14 6677 15 16
E ffffffff ffffffff 1 0 2 0 7b 1 1 2 0 1 00000001 00000000 00000064 0000007b ae145808 31415926 56fe098a 01000200 1003a4a0 00000001 00010002 00000088 32143210 7 11 12 13 14 11223897 15 16
E ffffffff ffffffff 1 0 4 ffffffff 0 7 0 0 0 1 00000001 00000000 ffffffff 000186a0 00000051 00000052 00000053 00000054 00000000 00000007 00010010 00000088 32143210 5 11 14 2233 15 16
E ffffffff ffffffff 1 0 8 80000000 0 80000001 2 0 0 1 00000001 00000000 80000000 000186a0 00000051 00000052 00000053 00000054 00000000 80000001 00010020 00000088 32143210 5 11 14 2233 15 16
E ffffffff ffffffff 1 0 ffffffff 5 a ffffffff 3 2 0 1 00000001 00000000 00000005 0000000a ae145808 31415926 56fe098a 01000200 1003a4a0 ffffffff 00010032 00000088 32143210 7 11 12 13 14 11223897 15 16
E 1 0 1 0 f1f 64 30d40 0 1 1 0 1 00000001 00000000 00000400 00000499 00000051 00000052 00000053 00000054 00000055 00000099 00000044 00000088 32143210 6 11 12 14 6677 15 16
E 80000000 3 7fffffff 0 f1f 64 30d40 0 3 2 0 1 7fffffff 00000000 00000064 00030d40 ae145808 31415926 56fe098a 01000200 1003a4a0 00000000 00010032 00000088 32143210 7 11 12 13 14 11223897 15 16
E 7fffffff ffffffff 80000000 7 f1f 64 30d40 0 3 2 0 1 7fffffff ffffffff 00000400 00000499 00000051 00000052 00000053 00000054 00000055 00000099 00000044 00000088 32143210 7 11 12 13 14 11223897 15 16
E 1 80000000 1 7fffffff f1f 64 30d40 0 1 1 0 1 00000001 7fffffff 00000064 00030d40 ae145808 31415926 56fe098a 01000200 1003a4a0 00000000 00000032 00000088 32143210 6 11 12 14 6677 15 16
E 1 7fffffff 1 80000000 f1f 64 30d40 0 1 1 0 1 00000001 7fffffff 00000400 00000499 00000051 00000052 00000053 00000054 00000055 00000099 00000044 00000088 32143210 6 11 12 14 6677 15 16
Q 0 3 0 00000000 00000099 00000000 00000000 00000000 00000400 00000499 00000051 00000052 00000053 00000054 00000055 00000099 00000000 00000088 32143210 0
Q 1 3 0 00000700 00000099 00000000 00000000 00000000 00000400 00000499 00000051 00000052 00000053 00000054 00000055 00000099 00000700 00000088 32143210 0
Q 2 0 0 00000022 7ffff401 7ffff402 00000005 0000000a 00000064 000186a0 ae145808 31415926 56fe098a 01000200 1003a4a0 00002222 00000022 00000088 80431111 16 10 11 12 13 14 11223897 15 16 11 12 13 14 11223897 15 16 11 12 13 14 11223897 15 16
Q 2 1 0 00000022 00002222 7ffff402 00000005 0000000a 00000064 000186a0 ae145808 31415926 56fe098a 01000200 1003a4a0 00002222 00000022 00000088 80431111 16 10 11 12 13 14 11223897 15 16 11 12 13 14 11223897 15 16 11 12 13 14 11223897 15 16
Q 2 2 0 00000022 7ffff401 0000000a 00000005 0000000a 00000064 000186a0 ae145808 31415926 56fe098a 01000200 1003a4a0 00002222 00000022 00000088 80431111 16 10 11 12 13 14 11223897 15 16 11 12 13 14 11223897 15 16 11 12 13 14 11223897 15 16
Q 2 3 0 00000022 00002222 0000000a 00000005 0000000a 00000064 000186a0 ae145808 31415926 56fe098a 01000200 1003a4a0 00002222 00000022 00000088 80431111 16 10 11 12 13 14 11223897 15 16 11 12 13 14 11223897 15 16 11 12 13 14 11223897 15 16
Q 2 4 0 00000022 0000000a 7ffff402 00000005 0000000a 00000064 000186a0 ae145808 31415926 56fe098a 01000200 1003a4a0 00002222 00000022 00000088 80431111 16 10 11 12 13 14 11223897 15 16 11 12 13 14 11223897 15 16 11 12 13 14 11223897 15 16
Q 2 3 1 00000000 00000099 00000000 00000000 00000000 00000400 00000499 00000051 00000052 00000053 00000054 00000055 00000099 00000000 00000088 80431111 4 10 11 11 11
Q 2 3 2 00000000 00000099 00000000 00000000 00000000 00000400 00000499 00000051 00000052 00000053 00000054 00000055 00000099 00000000 00000088 80431111 13 10 11 12 13 14 11223897 16 11 12 13 14 11223897 16 11 12 13 14 11223897 16
Q 2 3 3 00000000 00000099 00000000 00000000 00000000 00000400 00000499 00000051 00000052 00000053 00000054 00000055 00000099 00000000 00000088 80431111 16 10 11 12 13 14 11223897 15 16 11 12 13 14 11223897 15 16 11 12 13 14 11223897 15 16
Q 3 3 0 00000700 00000099 00000000 00000000 00000000 00000400 00000499 00000051 00000052 00000053 00000054 00000055 00000099 00000700 00000088 32143210 0
Q 3 4 0 00000700 00000000 7ffff402 00000000 00000000 00000400 00000499 00000051 00000052 00000053 00000054 00000055 00000099 00000700 00000088 32143210 0
"#;
