use super::effect_basis_3ef0;
use crate::X87Stack;

#[derive(Clone, Copy, Debug)]
struct Input {
    axis: [u32; 3],
    position: [u32; 3],
    mxcsr: u32,
    mode: u32,
}

struct NativeCase {
    name: &'static str,
    input: Input,
    matrix: [u32; 16],
    status: u16,
    tags: u16,
    st_hex: &'static str,
    mxcsr: u32,
}

// Raw results from the unmodified GOG Control.dll and Ngi32.dll. Resource
// cases use independent CPT inputs. The ray uses the caller's stored position.
#[rustfmt::skip]
const NATIVE: &[NativeCase] = &[
    NativeCase {
        name: "camera_p0002",
        input: Input {
            axis: [0x3b735c14, 0x3f7fbc61, 0xbd39672c],
            position: [0x43d8b60a, 0x4422863d, 0x40c8aac5],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x3b735c14, 0xbf7ffc50, 0x39306bae, 0x43d8b60a,
            0x3f7fbc61, 0x3b7398eb, 0x3d396480, 0x4422863d,
            0xbd39672c, 0x00000000, 0x3f7fb99a, 0x40c8aac5,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0120, tags: 0xffff,
        st_hex: "00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000b2b8fffebf000000000050fcfffebf0000000000c5aac80140",
        mxcsr: 0x00001fa0,
    },
    NativeCase {
        name: "cpt_main_jet_01",
        input: Input {
            axis: [0x00000000, 0xbf800000, 0x00000000],
            position: [0xbf0b058d, 0x400f0bd5, 0xc0a56118],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x00000000, 0x3f800000, 0x80000000, 0xbf0b058d,
            0xbf800000, 0x00000000, 0x00000000, 0x400f0bd5,
            0x00000000, 0x00000000, 0x3f800000, 0xc0a56118,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x4000, tags: 0xffff,
        st_hex: "00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ffbf0000000000000080ff3f00000000001861a501c0",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "cpt_main_jet_01a",
        input: Input {
            axis: [0xbec12a8e, 0xbf6d14e6, 0x00000000],
            position: [0xbf0b058d, 0x400f0bd5, 0xc0a56118],
            mxcsr: 0x00001f80, mode: 1,
        },
        matrix: [
            0xbec12a8e, 0x3f6d14e6, 0x00000000, 0xbf0b058d,
            0xbf6d14e6, 0xbec12a8e, 0x00000000, 0x400f0bd5,
            0x00000000, 0x00000000, 0x3f800000, 0xc0a56118,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x7820, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000b48fdbfebf0000000000e614edfe3f00000000001861a501c0",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "cpt_ray_01a_post_caller",
        input: Input {
            axis: [0x3e2d5f06, 0x3f41c23c, 0xbf2199ec],
            position: [0x3ee04837, 0x405ebe3a, 0xc027ca43],
            mxcsr: 0x00001f80, mode: 2,
        },
        matrix: [
            0x3e2d5f06, 0xbf79d07d, 0x3e0d1a82, 0x3ee04837,
            0x3f41c23c, 0x3e5f8754, 0x3f1db253, 0x405ebe3a,
            0xbf2199ec, 0x00000000, 0x3f4689d0, 0xc027ca43,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3120, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f0000000000000000000000000000000000000000000000000000000000000000000000b913bdfebf00000000007dd0f9febf000000000043caa700c0",
        mxcsr: 0x00001fa0,
    },
    NativeCase {
        name: "cpt_engine_main",
        input: Input {
            axis: [0xbeffff80, 0xbf5d66b3, 0xbd390e43],
            position: [0xbf19999a, 0xc0e77690, 0xbfa59cb4],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0xbeffff80, 0x3f5d9e0d, 0xbcb93c2a, 0xbf19999a,
            0xbf5d66b3, 0xbf001fc0, 0xbd203390, 0xc0e77690,
            0xbd390e43, 0x00000000, 0x3f7fba19, 0xbfa59cb4,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0120, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000059aabffebf00000000000d9eddfe3f0000000000b49ca5ffbf",
        mxcsr: 0x00001fa0,
    },
    NativeCase {
        name: "all_zero",
        input: Input {
            axis: [0x00000000, 0x00000000, 0x00000000],
            position: [0x3f800000, 0xc0000000, 0x40400000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x00000000, 0x3f800000, 0x00000000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0xc0000000,
            0x00000000, 0x00000000, 0x00000000, 0x40400000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x4000, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f00000000000000c00040",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "negative_zero",
        input: Input {
            axis: [0x80000000, 0x80000000, 0x80000000],
            position: [0x3f800000, 0xc0000000, 0x40400000],
            mxcsr: 0x00001f80, mode: 1,
        },
        matrix: [
            0x80000000, 0x3f800000, 0x00000000, 0x3f800000,
            0x80000000, 0x00000000, 0x00000000, 0xc0000000,
            0x80000000, 0x00000000, 0x00000000, 0x40400000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x7800, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000800000000000000080ff3f00000000000000c00040",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "zero_y",
        input: Input {
            axis: [0x3f800000, 0x00000000, 0x3f800000],
            position: [0x3f800000, 0xc0000000, 0x40400000],
            mxcsr: 0x00001f80, mode: 2,
        },
        matrix: [
            0x3f800000, 0x00000000, 0xbf800000, 0x3f800000,
            0x00000000, 0x3f800000, 0x00000000, 0xc0000000,
            0x3f800000, 0x00000000, 0x3f800000, 0x40400000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3020, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000c00040",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "negative_zero_y",
        input: Input {
            axis: [0x3f800000, 0x80000000, 0x00000000],
            position: [0x3f800000, 0xc0000000, 0x40400000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x80000000, 0x3f800000,
            0x80000000, 0x3f800000, 0x00000000, 0xc0000000,
            0x00000000, 0x00000000, 0x3f800000, 0x40400000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0000, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000800000000000000000000000000000000000c00040",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "nan_x",
        input: Input {
            axis: [0x7fc12345, 0x3f800000, 0x00000000],
            position: [0x3f800000, 0xc0000000, 0x40400000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x7fc12345, 0x3f800000, 0x00000000, 0x3f800000,
            0x3f800000, 0x00000000, 0x7fc12345, 0xc0000000,
            0x00000000, 0x00000000, 0x7fc12345, 0x40400000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x4501, tags: 0xffff,
        st_hex: "00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f00000000000000c00040",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "snan_y",
        input: Input {
            axis: [0x3f800000, 0x7fa12345, 0x00000000],
            position: [0x3f800000, 0xc0000000, 0x40400000],
            mxcsr: 0x00001f80, mode: 1,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x7fe12345, 0x3f800000,
            0x7fe12345, 0x3f800000, 0x00000000, 0xc0000000,
            0x00000000, 0x00000000, 0x7fe12345, 0x40400000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3801, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000004523e1ff7f0000000000000000000000000000000000c00040",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "xy_no_normalize",
        input: Input {
            axis: [0x3f800000, 0x3f800000, 0x00000000],
            position: [0x3f800000, 0xc0000000, 0x40400000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x3f800000, 0xbf800000, 0x00000000, 0x3f800000,
            0x3f800000, 0x3f800000, 0x80000000, 0xc0000000,
            0x00000000, 0x00000000, 0x40000000, 0x40400000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x4000, tags: 0xffff,
        st_hex: "00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ffbf0000000000000080ffbf00000000000000c00040",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "xy_negative_z",
        input: Input {
            axis: [0x3f800000, 0x3f800000, 0x80000000],
            position: [0x3f800000, 0xc0000000, 0x40400000],
            mxcsr: 0x00001f80, mode: 2,
        },
        matrix: [
            0x3f800000, 0xbf800000, 0x00000000, 0x3f800000,
            0x3f800000, 0x3f800000, 0x00000000, 0xc0000000,
            0x80000000, 0x00000000, 0x40000000, 0x40400000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x7020, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f0000000000000000000000000000000000000000000000000000000000000000000000000080ffbf0000000000000080ffbf00000000000000c00040",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "nan_z",
        input: Input {
            axis: [0x3f800000, 0x3f800000, 0xffc54321],
            position: [0x3f800000, 0xc0000000, 0x40400000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x3f800000, 0xbf800000, 0xffc54321, 0x3f800000,
            0x3f800000, 0x3f800000, 0xffc54321, 0xc0000000,
            0xffc54321, 0x00000000, 0x40000000, 0x40400000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x4501, tags: 0xffff,
        st_hex: "00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ffbf0000000000000080ffbf00000000000000c00040",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "snan_z",
        input: Input {
            axis: [0x3f800000, 0x3f800000, 0x7fa12345],
            position: [0x3f800000, 0xc0000000, 0x40400000],
            mxcsr: 0x00001f80, mode: 1,
        },
        matrix: [
            0x3f800000, 0xbf800000, 0x7fe12345, 0x3f800000,
            0x3f800000, 0x3f800000, 0x7fe12345, 0xc0000000,
            0x7fe12345, 0x00000000, 0x40000000, 0x40400000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x7d01, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ffbf0000000000000080ffbf00000000000000c00040",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "tiny_ftz_off",
        input: Input {
            axis: [0x00000001, 0x80000001, 0x00000001],
            position: [0x3f800000, 0xc0000000, 0x40400000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x00000001, 0x13a1e800, 0x80000000, 0x3f800000,
            0x80000001, 0x13a1e800, 0x00000000, 0xc0000000,
            0x00000001, 0x00000000, 0x00000000, 0x40400000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0032, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000e8a112bf000000000000e8a1a73f00000000000000c00040",
        mxcsr: 0x00001fb2,
    },
    NativeCase {
        name: "tiny_ftz_on",
        input: Input {
            axis: [0x00000001, 0x80000001, 0x00000001],
            position: [0x3f800000, 0xc0000000, 0x40400000],
            mxcsr: 0x00009f80, mode: 2,
        },
        matrix: [
            0x00000001, 0x13a1e800, 0x80000000, 0x3f800000,
            0x80000001, 0x13a1e800, 0x00000000, 0xc0000000,
            0x00000001, 0x00000000, 0x00000000, 0x40400000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3032, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f000000000000000000000000000000000000000000000000000000000000000000000000e8a112bf000000000000e8a1a73f00000000000000c00040",
        mxcsr: 0x00009fb2,
    },
    NativeCase {
        name: "infinite_x",
        input: Input {
            axis: [0x7f800000, 0x3f800000, 0x3f800000],
            position: [0x3f800000, 0xc0000000, 0x40400000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x7f800000, 0x80000000, 0xffc00000, 0x3f800000,
            0x3f800000, 0xffc00000, 0xffc00000, 0xc0000000,
            0x3f800000, 0x00000000, 0xffc00000, 0x40400000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0001, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000800000000000000000008000000000000000c00040",
        mxcsr: 0x00001f81,
    },
    NativeCase {
        name: "infinite_y",
        input: Input {
            axis: [0x3f800000, 0xff800000, 0x3f800000],
            position: [0x3f800000, 0xc0000000, 0x40400000],
            mxcsr: 0x00009f80, mode: 1,
        },
        matrix: [
            0x3f800000, 0xffc00000, 0xffc00000, 0x3f800000,
            0xff800000, 0x00000000, 0xffc00000, 0xc0000000,
            0x3f800000, 0x00000000, 0xffc00000, 0x40400000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3801, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000c0ffff00000000000000c0ffff00000000000000c00040",
        mxcsr: 0x00009f81,
    },
    NativeCase {
        name: "position_payloads",
        input: Input {
            axis: [0x3f800000, 0x3f800000, 0x3f800000],
            position: [0x80000000, 0x7fa12345, 0xffc54321],
            mxcsr: 0x00001fa0, mode: 2,
        },
        matrix: [
            0x3f800000, 0xbf350000, 0xbf350000, 0x80000000,
            0x3f800000, 0x3f350000, 0xbf350000, 0x7fe12345,
            0x3f800000, 0x00000000, 0x3fb50000, 0xffc54321,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3021, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f00000000000000000000000000000000000000000000000000000000000000000000000000b5febf00000000000000b5febf00000000002143c5ffff",
        mxcsr: 0x00001fa0,
    },
];

fn evaluate(input: Input) -> ([u32; 16], X87Stack, u32) {
    let mut stack = X87Stack::EMPTY;
    if input.mode >= 1 {
        stack.fld_m32(0x3fc0_0000);
    }
    if input.mode >= 2 {
        stack.fld_m32(0xc010_0000);
        stack.status |= 0x0020;
    }
    let mut mxcsr = input.mxcsr;
    let matrix = effect_basis_3ef0(&mut stack, input.axis, input.position, &mut mxcsr);
    (matrix, stack, mxcsr)
}

#[test]
fn native_matrix_and_machine_state() {
    assert_eq!(NATIVE.len(), 20);
    for case in NATIVE {
        let (matrix, stack, mxcsr) = evaluate(case.input);
        assert_eq!(matrix, case.matrix, "{} matrix", case.name);
        assert_eq!(stack.status, case.status, "{} SW", case.name);
        assert_eq!(stack.tags, case.tags, "{} TW", case.name);
        assert_eq!(
            crate::oracle::hex(&stack.st.concat()),
            case.st_hex,
            "{} ST",
            case.name
        );
        assert_eq!(mxcsr, case.mxcsr, "{} MXCSR", case.name);
    }
}

// The 32-byte request is followed by the 156-byte native result. The request
// remains in the compared packet so accidental input changes are visible.
const REQUEST: usize = 32;
const RESULT: usize = 156;

fn packet(input: Input) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(REQUEST + RESULT);
    for word in input
        .axis
        .into_iter()
        .chain(input.position)
        .chain([input.mxcsr, input.mode])
    {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.resize(REQUEST + RESULT, 0xa5);
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESULT);
    let words: [u32; 8] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    let input = Input {
        axis: words[..3].try_into().unwrap(),
        position: words[3..6].try_into().unwrap(),
        mxcsr: words[6],
        mode: words[7],
    };
    let (matrix, stack, mxcsr) = evaluate(input);
    let mut result = Vec::with_capacity(RESULT);
    for word in matrix
        .into_iter()
        .chain([u32::from(stack.status), u32::from(stack.tags)])
    {
        result.extend_from_slice(&word.to_le_bytes());
    }
    result.extend_from_slice(&stack.st.concat());
    result.extend_from_slice(&mxcsr.to_le_bytes());
    bytes[REQUEST..].copy_from_slice(&result);
    0
}

fn original_packets(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use std::io::Write;
    use std::path::Path;
    use std::process::{Command, Stdio};

    let exe = std::env::var_os("FPARKAN_CONTROL_EFFECT_BASIS_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-effect-basis.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut child = Command::new(&exe)
        .arg(root)
        .arg("--stdio")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("could not start {}: {error}", exe.display()));
    let mut stdin = child.stdin.take().expect("piped native stdin");
    let request: Vec<u8> = inputs
        .iter()
        .flat_map(|p| p[..REQUEST].iter().copied())
        .collect();
    let writer = std::thread::spawn(move || stdin.write_all(&request));
    let output = child.wait_with_output().expect("wait for native oracle");
    let written = writer.join().expect("native input writer");
    assert!(
        output.status.success(),
        "native oracle exited {}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    written.expect("write native inputs");
    assert_eq!(output.stdout.len(), inputs.len() * RESULT);
    inputs
        .iter()
        .zip(output.stdout.chunks_exact(RESULT))
        .map(|(input, result)| {
            let mut packet = input.clone();
            packet[REQUEST..].copy_from_slice(result);
            (0, packet)
        })
        .collect()
}

#[test]
#[ignore = "requires the 32-bit control-effect-basis.exe and GOG Control.dll/Ngi32.dll"]
fn branch_vectors_match_original() {
    let inputs: Vec<_> = NATIVE.iter().map(|case| packet(case.input)).collect();
    let results = original_packets(&inputs);
    for (case, (input, (_, expected))) in NATIVE.iter().zip(inputs.iter().zip(results)) {
        let mut actual = input.clone();
        run_packet(&mut actual);
        assert_eq!(actual, expected, "{} packet", case.name);
    }
}

#[test]
#[ignore = "requires the 32-bit control-effect-basis.exe and GOG Control.dll/Ngi32.dll"]
fn generated_inputs_match_original() {
    use crate::property;
    use proptest::prelude::*;

    const SPECIAL: [u32; 16] = [
        0,
        0x8000_0000,
        1,
        0x8000_0001,
        0x007f_ffff,
        0x0080_0000,
        0x3f00_0000,
        0x3f80_0000,
        0xbf80_0000,
        0x4000_0000,
        0x7f7f_ffff,
        0xff7f_ffff,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0xffa5_4321,
    ];
    let word = || {
        prop_oneof![
            3 => any::<u32>(),
            4 => proptest::sample::select(SPECIAL.to_vec()),
            4 => (any::<u32>(), 120_u32..=134).prop_map(|(bits, exponent)|
                (bits & 0x807f_ffff) | (exponent << 23)),
        ]
    };
    let vector = || {
        prop_oneof![
            4 => proptest::array::uniform3(word()),
            2 => (word(), word(), proptest::sample::select(vec![0, 0x8000_0000]))
                .prop_map(|(x, y, z)| [x, y, z]),
            2 => proptest::sample::select(NATIVE.iter().map(|c| c.input.axis).collect::<Vec<_>>()),
        ]
    };
    property::compare(
        "Control.dll RVA 0x3ef0",
        property::seed(0x3ef0),
        1024,
        (
            vector(),
            vector(),
            proptest::sample::select(vec![0x1f80, 0x1fa0, 0x9f80, 0x9fa0]),
            0_u32..3,
        ),
        |(axis, position, mxcsr, mode)| {
            packet(Input {
                axis,
                position,
                mxcsr,
                mode,
            })
        },
        original_packets,
        run_packet,
    );
}
