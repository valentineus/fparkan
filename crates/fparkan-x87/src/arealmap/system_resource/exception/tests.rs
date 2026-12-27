use super::*;
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const SOURCE: u32 = 0x1000;
const OBJECT: u32 = 0x2000;
const SUMMARY: u32 = 0x3000;
const DETAIL: u32 = 0x4000;

#[derive(Default)]
struct FormatTrace(Vec<[u32; 5]>);

impl SystemExceptionFormatHost for FormatTrace {
    fn format_2e460(
        &mut self,
        _: &mut Heap,
        destination: u32,
        format: u32,
        arguments: &[u32],
        _: u32,
    ) {
        let destination = match destination {
            SUMMARY => 1,
            DETAIL => 2,
            _ => panic!("unexpected destination"),
        };
        let format = format.wrapping_sub(IMAGE);
        let mut call = [destination, format, arguments.len() as u32, 0, 0];
        match format {
            0x3fe08 => call[3] = arguments[0],
            0x3fe24 => {
                call[3] = arguments[0].wrapping_sub(IMAGE);
                call[4] = arguments[1].wrapping_sub(OBJECT);
            }
            0x3fdf0 => assert!(arguments.is_empty()),
            _ => panic!("unexpected format {format:#x}"),
        }
        self.0.push(call);
    }
}

fn fixture(code: u32, length: u32) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(SOURCE, vec![0xcccc_cccc; 66]);
    heap.blocks.insert(OBJECT, vec![0xcdcd_cdcd; 66]);
    heap.set_word(SOURCE + 4, code, 0);
    for index in 0..length {
        heap.set_byte(SOURCE + 8 + index, b'A' + (index % 26) as u8, 0);
    }
    if length < 255 {
        heap.set_byte(SOURCE + 8 + length, 0, 0);
    }
    heap
}

#[test]
fn copy_preserves_last_byte_and_format_selects_signed_code() {
    for code in [0, 12, 13, u32::MAX, 0x8000_0000, 0x7fff_ffff] {
        let mut heap = fixture(code, 254);
        assert_eq!(
            copy_system_exception_2c9a0(&mut heap, OBJECT, SOURCE, IMAGE),
            OBJECT
        );
        assert_eq!(heap.byte(OBJECT + 0x107, 0), 0xcd);
        assert_eq!(heap.word(OBJECT, 0), IMAGE + 0x39be0);
        assert_eq!(heap.word(OBJECT + 4, 0), code);
        let mut trace = FormatTrace::default();
        format_system_exception_2ca10(&mut heap, OBJECT, SUMMARY, DETAIL, IMAGE, &mut trace);
        assert_eq!(trace.0[0], [1, 0x3fe08, 1, code, 0]);
        let expected = if code <= 12 {
            [2, 0x3fe24, 2, 0x3fab0 + code * 64, 8]
        } else {
            [2, 0x3fdf0, 0, 0, 0]
        };
        assert_eq!(trace.0[1], expected);
    }
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 exception oracle"]
fn copy_and_format_dispatch_match_native() {
    let dll = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"))
        .join("ArealMap.dll");
    let oracle = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_EXCEPTION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-exception.exe")
        });
    let output = Command::new(oracle).arg(dll).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let bytes = output.stdout;
    let mut at = 0;
    let word = |at: &mut usize| {
        let value = u32::from_le_bytes(bytes[*at..*at + 4].try_into().unwrap());
        *at += 4;
        value
    };
    for code in (0..=13).chain([u32::MAX, 0x8000_0000, 0x7fff_ffff]) {
        for length in [0, 1, 254, 255] {
            assert_eq!(word(&mut at), code);
            assert_eq!(word(&mut at), length);
            let mut heap = fixture(code, length);
            copy_system_exception_2c9a0(&mut heap, OBJECT, SOURCE, IMAGE);
            let native = &bytes[at..at + 0x108];
            at += 0x108;
            // The native vtable is normalized to its RVA in the oracle.
            assert_eq!(
                &heap.bytes(OBJECT, 0)[4..],
                &native[4..],
                "code {code}, len {length}"
            );
            assert_eq!(
                heap.word(OBJECT, 0),
                IMAGE + u32::from_le_bytes(native[..4].try_into().unwrap())
            );
            let count = word(&mut at);
            let mut trace = FormatTrace::default();
            if length != 255 {
                format_system_exception_2ca10(
                    &mut heap, OBJECT, SUMMARY, DETAIL, IMAGE, &mut trace,
                );
            }
            assert_eq!(trace.0.len(), count as usize);
            for call in trace.0 {
                let native = std::array::from_fn(|_| word(&mut at));
                assert_eq!(call, native, "code {code}, len {length}");
            }
        }
    }
    assert_eq!(at, bytes.len());
}
