use crate::{
    fld32,
    ngi32::fast::{
        copy_offset_1e5d0, local_array_1cd70, local_point_1cf50, matrix_differs_1dff0,
        matrix_product_1c540, matrix_product_1c620, normalize_1d6f0, normalize_length_1df50,
        pack_colors_1d8f0, quaternion_matrix_17d70, quaternion_matrix_1d830,
        quaternion_slerp_15d80, rotate_1ca00, rotate_scale_1cad0, scaled_local_1dbf0,
        scaled_local_1dc70, transform_array_1d280,
    },
    ngi32::point::{transform_23fc0, transform_240a0},
    oracle::{self, compare_abi},
    Real, X87Stack,
};

mod quaternion_14330;

// GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
// g_FastProc entries (x87 and SSE), harness ABI `ngifast` (tools/oracle/ngi_fast.inl).
const PRODUCT: u32 = 0x1c540;
const PRODUCT_ALIGNED: u32 = 0x1c620;
const ROTATE: u32 = 0x1ca00;
const ROTATE_SCALE: u32 = 0x1cad0;
const LOCAL_ARRAY: u32 = 0x1cd70;
const LOCAL_POINT: u32 = 0x1cf50;
const TRANSFORM_ARRAY: u32 = 0x1d280;
const NORMALIZE: u32 = 0x1d6f0;
const QUATERNION: u32 = 0x1d830;
const QUATERNION_X87: u32 = 0x17d70;
const SLERP: u32 = 0x15d80;
const PACK_COLORS: u32 = 0x1d8f0;
const SCALED_LOCAL: u32 = 0x1dbf0;
const SCALED_LOCAL_ALIGNED: u32 = 0x1dc70;
const NORMALIZE_LENGTH: u32 = 0x1df50;
const MATRIX_DIFFERS: u32 = 0x1dff0;
const COPY_OFFSET: u32 = 0x1e5d0;
const TRANSFORM_POINT: u32 = 0x23fc0;
const TRANSFORM_DIRECTION: u32 = 0x240a0;

const METHODS: [u32; 19] = [
    SLERP,
    QUATERNION_X87,
    PRODUCT,
    PRODUCT_ALIGNED,
    ROTATE,
    ROTATE_SCALE,
    LOCAL_ARRAY,
    LOCAL_POINT,
    TRANSFORM_ARRAY,
    NORMALIZE,
    QUATERNION,
    PACK_COLORS,
    SCALED_LOCAL,
    SCALED_LOCAL_ALIGNED,
    NORMALIZE_LENGTH,
    MATRIX_DIFFERS,
    COPY_OFFSET,
    TRANSFORM_POINT,
    TRANSFORM_DIRECTION,
];
// Methods that touch the x87/MMX register file.
const X87_METHODS: [u32; 10] = [
    SLERP,
    QUATERNION_X87,
    PRODUCT,
    PRODUCT_ALIGNED,
    QUATERNION,
    PACK_COLORS,
    NORMALIZE_LENGTH,
    COPY_OFFSET,
    TRANSFORM_POINT,
    TRANSFORM_DIRECTION,
];

// The writable cell at Ngi32.dll RVA 0x3722c.
const CELL: u32 = 0x3722c;

// Packet words: method, ECX, EDX, arg[0..3], MXCSR, EAX, cell, status, tags.
const CSR: usize = 7;
const ST: usize = 48;
const BUFFER: usize = 128;
const PACKET: usize = 640;

const MXCSRS: [u32; 3] = [0x1f80, 0x9f80, 0x1fbf];
const PATTERNS: u32 = 5;

const SPECIAL: [u32; 16] = [
    0, 0x80000000, 0x7f800000, 0xff800000, 1, 0x807fffff, 0x3f800000, 0xbf800000, 0x7fc01234,
    0xffc05678, 0x7f800111, 0x40000000, 0x7f7fffff, 0x00800000, 0x34000000, 0xc0000000,
];

// Zero, signed zero, denormals, overflow, the RSQRTSS floor, infinity and NaN.
const FIXED_VEC3: [[u32; 3]; 10] = [
    [0, 0, 0],
    [0x80000000, 0, 0x80000000],
    [1, 0, 0],
    [0x00800000, 0x807fffff, 0],
    [0x7f7fffff, 0x7f7fffff, 0],
    [0x40400000, 0x40800000, 0],
    [0x1f000000, 0x1f000000, 0x1f000000],
    [0x10000000, 0, 0],
    [0x7f800000, 0x3f800000, 0],
    [0x7fc01234, 0, 0x3f800000],
];

#[derive(Clone, Copy)]
struct Call {
    ecx: u32,
    edx: u32,
    args: [u32; 4],
}

const fn call(ecx: u32, edx: u32, args: [u32; 4]) -> Call {
    Call { ecx, edx, args }
}

// Buffer offsets. Each pointer is misaligned in turn, and outputs alias inputs.
fn layouts(method: u32) -> Vec<Call> {
    match method {
        // ECX and EDX quaternions, arg0 output, arg1 interpolation bits.
        SLERP => vec![
            call(0, 64, [128, 0, 0, 0]),
            call(1, 65, [129, 0, 0, 0]),
            call(0, 64, [0, 0, 0, 0]),
            call(0, 64, [64, 0, 0, 0]),
            call(0, 1, [8, 0, 0, 0]),
            call(484, 496, [488, 0, 0, 0]),
        ],
        // ECX destination, EDX left matrix, arg0 right matrix.
        PRODUCT => vec![
            call(0, 64, [128, 0, 0, 0]),
            call(4, 64, [128, 0, 0, 0]),
            call(0, 68, [128, 0, 0, 0]),
            call(0, 64, [132, 0, 0, 0]),
            call(8, 72, [136, 0, 0, 0]),
            call(64, 64, [128, 0, 0, 0]),
            call(128, 64, [128, 0, 0, 0]),
            call(68, 68, [128, 0, 0, 0]),
            call(132, 64, [132, 0, 0, 0]),
            call(96, 64, [128, 0, 0, 0]),
            call(100, 68, [140, 0, 0, 0]),
        ],
        PRODUCT_ALIGNED => vec![
            call(0, 64, [128, 0, 0, 0]),
            call(0, 68, [128, 0, 0, 0]),
            call(64, 64, [128, 0, 0, 0]),
            call(128, 64, [128, 0, 0, 0]),
            call(96, 64, [128, 0, 0, 0]),
        ],
        // ECX matrix, EDX vector in place.
        ROTATE => vec![
            call(0, 64, [0; 4]),
            call(0, 68, [0; 4]),
            call(16, 100, [0; 4]),
            call(0, 4, [0; 4]),
            call(0, 36, [0; 4]),
        ],
        // ECX matrix, EDX scale, arg0 vector in place.
        ROTATE_SCALE | LOCAL_POINT => vec![
            call(0, 64, [80, 0, 0, 0]),
            call(0, 68, [84, 0, 0, 0]),
            call(0, 64, [64, 0, 0, 0]),
            call(0, 64, [8, 0, 0, 0]),
            call(16, 4, [100, 0, 0, 0]),
        ],
        // ECX destination array, EDX matrix, scale, source, stride, count.
        LOCAL_ARRAY => vec![
            call(288, 0, [48, 64, 12, 0]),
            call(288, 0, [48, 64, 12, 1]),
            call(288, 0, [48, 64, 12, 3]),
            call(288, 0, [48, 64, 16, 3]),
            call(292, 0, [48, 68, 20, 3]),
            call(288, 0, [48, 64, 64, 3]),
            call(288, 0, [48, 64, 28, 7]),
            call(288, 0, [48, 64, 12, 16]),
            call(64, 0, [48, 64, 12, 3]),
            call(68, 0, [48, 64, 12, 3]),
            call(60, 0, [48, 64, 16, 3]),
            call(64, 448, [400, 64, 36, 3]),
        ],
        // ECX destination array, EDX matrix, source, stride, count.
        TRANSFORM_ARRAY => vec![
            call(288, 0, [64, 12, 0, 0]),
            call(288, 0, [64, 12, 1, 0]),
            call(288, 0, [64, 12, 3, 0]),
            call(288, 0, [64, 16, 3, 0]),
            call(292, 0, [68, 20, 3, 0]),
            call(288, 0, [64, 64, 3, 0]),
            call(288, 0, [64, 28, 7, 0]),
            call(288, 0, [64, 12, 16, 0]),
            call(64, 0, [64, 12, 3, 0]),
            call(68, 0, [64, 12, 3, 0]),
            call(60, 0, [64, 16, 3, 0]),
            call(64, 448, [400, 36, 3, 0]),
        ],
        // ECX vector in place.
        NORMALIZE | NORMALIZE_LENGTH => vec![
            call(0, 0, [0; 4]),
            call(4, 0, [0; 4]),
            call(12, 0, [0; 4]),
            call(500, 0, [0; 4]),
        ],
        // ECX quaternion, EDX matrix. The x87 entry permits overlapping operands.
        QUATERNION_X87 => vec![
            call(0, 64, [0; 4]),
            call(4, 128, [0; 4]),
            call(0, 0, [0; 4]),
            call(64, 48, [0; 4]),
            call(8, 4, [0; 4]),
            call(4, 0, [0; 4]),
            call(60, 0, [0; 4]),
            call(68, 8, [0; 4]),
        ],
        // ECX quaternion, EDX matrix.
        QUATERNION => vec![
            call(0, 64, [0; 4]),
            call(4, 128, [0; 4]),
            call(0, 0, [0; 4]),
            call(64, 48, [0; 4]),
            call(8, 4, [0; 4]),
        ],
        // ECX 8 output bytes, EDX and arg0 colors.
        PACK_COLORS => vec![
            call(64, 0, [16, 0, 0, 0]),
            call(68, 32, [48, 0, 0, 0]),
            call(0, 0, [16, 0, 0, 0]),
            call(20, 16, [16, 0, 0, 0]),
            call(504, 480, [496, 0, 0, 0]),
        ],
        // ECX matrix, EDX vector in place. x87 permits byte-aligned overlap.
        TRANSFORM_POINT | TRANSFORM_DIRECTION => vec![
            call(0, 64, [0; 4]),
            call(1, 65, [0; 4]),
            call(0, 1, [0; 4]),
            call(4, 0, [0; 4]),
            call(16, 21, [0; 4]),
            call(48, 79, [0; 4]),
            call(0, 36, [0; 4]),
            call(452, 499, [0; 4]),
            call(464, 500, [0; 4]),
        ],
        // ECX matrix, EDX vector in place.
        SCALED_LOCAL => vec![
            call(0, 64, [0; 4]),
            call(4, 64, [0; 4]),
            call(8, 68, [0; 4]),
            call(12, 100, [0; 4]),
            call(0, 16, [0; 4]),
            call(4, 20, [0; 4]),
        ],
        SCALED_LOCAL_ALIGNED => vec![
            call(0, 64, [0; 4]),
            call(16, 68, [0; 4]),
            call(0, 16, [0; 4]),
        ],
        // Two 4x4 matrices. They never overlap partially.
        // Buffer offset 0 for both would model the null-pointer branch.
        MATRIX_DIFFERS => vec![
            call(0, 64, [0; 4]),
            call(4, 72, [0; 4]),
            call(64, 64, [0; 4]),
            call(32, 128, [0; 4]),
            call(128, 0, [0; 4]),
        ],
        _ => panic!("no layouts for RVA {method:#x}"),
    }
}

struct Lcg(u32);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        self.0
    }

    fn word(&mut self, pattern: u32) -> u32 {
        let seed = self.next();
        let ordinary = |seed: u32| (seed & 0x807f_ffff) | ((0x7a + (seed >> 24) % 8) << 23);
        match pattern {
            0 => ordinary(seed),
            1 => SPECIAL[(seed >> 28) as usize],
            2 => seed,
            // Colors and quaternion components in [0, 1].
            3 => seed % 0x3f80_0001,
            _ if seed >> 30 == 0 => SPECIAL[((seed >> 24) & 15) as usize],
            _ => ordinary(seed),
        }
    }
}

fn read_word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn put_words(bytes: &mut [u8], words: &[u32]) {
    let (slots, _) = bytes.as_chunks_mut::<4>();
    for (slot, word) in slots.iter_mut().zip(words) {
        *slot = word.to_le_bytes();
    }
}

// The tag FNSAVE computes from the register contents.
fn tag(real: &Real) -> u16 {
    let exponent = u16::from_le_bytes([real[8], real[9]]) & 0x7fff;
    let mantissa = u64::from_le_bytes(real[..8].try_into().unwrap());
    match exponent {
        0 if mantissa == 0 => 1,
        0 | 0x7fff => 2,
        _ if mantissa >> 63 == 0 => 2,
        _ => 0,
    }
}

// `occupied` registers from ST(0), arbitrary contents in every slot.
fn x87_state(rng: &mut Lcg, occupied: usize) -> X87Stack {
    let mut stack = X87Stack {
        status: 0,
        tags: 0xffff,
        st: [[0; 10]; 8],
    };
    if occupied == 0 {
        return stack;
    }
    let top = rng.next() >> 29;
    for i in 0..8 {
        let real = if i % 2 == 0 {
            fld32(f32::from_bits(rng.word(4)))
        } else {
            let mut real = [0; 10];
            put_words(&mut real, &[rng.next(), rng.next()]);
            real[8..].copy_from_slice(&rng.next().to_le_bytes()[..2]);
            real
        };
        stack.st[i] = real;
        if i < occupied {
            let shift = 2 * ((top as usize + i) & 7);
            stack.tags = (stack.tags & !(3 << shift)) | (tag(&real) << shift);
        }
    }
    // TOP, condition codes and sticky flags. ES and B stay clear.
    stack.status = ((top << 11) | (rng.next() & 0x473f)) as u16;
    stack
}

fn packet(
    method: u32,
    call: Call,
    mxcsr: u32,
    cell: u32,
    x87: &X87Stack,
    buffer: &[u8],
) -> Vec<u8> {
    let mut packet = vec![0; PACKET];
    let [a0, a1, a2, a3] = call.args;
    let words = [method, call.ecx, call.edx, a0, a1, a2, a3, mxcsr, 0, cell];
    put_words(&mut packet, &words);
    put_words(&mut packet[40..], &[x87.status.into(), x87.tags.into()]);
    for (slot, real) in packet[ST..BUFFER].chunks_exact_mut(10).zip(&x87.st) {
        slot.copy_from_slice(real);
    }
    packet[BUFFER..].copy_from_slice(buffer);
    packet
}

fn fill(rng: &mut Lcg, pattern: u32) -> Vec<u8> {
    let mut buffer = vec![0; PACKET - BUFFER];
    for slot in buffer.chunks_exact_mut(4) {
        slot.copy_from_slice(&rng.word(pattern).to_le_bytes());
    }
    buffer
}

// Rows 0..3 differ, all equal, -0 vs +0, the same QNaN, the same SNaN.
fn differ_case(rng: &mut Lcg, buffer: &mut [u8], call: Call, case: u32) {
    let (left, right) = (call.ecx as usize, call.edx as usize);
    buffer.copy_within(left..left + 64, right);
    let set = |buffer: &mut [u8], offset: usize, index: u32, value: u32| {
        put_words(&mut buffer[offset + 4 * index as usize..], &[value]);
    };
    match case {
        0..=3 => {
            let lanes = (rng.next() >> 28) | 1;
            for lane in (0..4).filter(|lane| (lanes >> lane) & 1 != 0) {
                let index = case * 4 + lane;
                let old = read_word(&buffer[right..], index as usize);
                let flip = rng.next() | 1;
                set(buffer, right, index, old ^ flip);
            }
        }
        4 => {}
        5 => {
            for row in 0..4 {
                let index = row * 4 + rng.next() % 4;
                set(buffer, left, index, 0);
                set(buffer, right, index, 0x80000000);
            }
        }
        _ => {
            let index = rng.next() % 16;
            let nan = if case == 6 { 0x7fc01234 } else { 0x7f800111 };
            set(buffer, left, index, nan);
            set(buffer, right, index, nan);
        }
    }
}

fn copy_vectors(rng: &mut Lcg) -> Vec<Vec<u8>> {
    let mut inputs = Vec::new();
    let mut push = |rng: &mut Lcg, args: [u32; 4], slots: usize| {
        let buffer = fill(rng, 2);
        let x87 = x87_state(rng, slots);
        let mxcsr = MXCSRS[args[3] as usize % 3];
        inputs.push(packet(
            COPY_OFFSET,
            call(0, 0, args),
            mxcsr,
            rng.next(),
            &x87,
            &buffer,
        ));
    };
    // The destination is dst + offset = 104 + align. Both parts vary.
    for align in 0..8 {
        for count in 0..=20 {
            // A zero count with an unaligned destination never terminates.
            if count == 0 && align != 0 {
                continue;
            }
            let dst = 32 + ((align + 3) & 7);
            let offset = 72 + align - ((align + 3) & 7);
            for slots in [0, 2, 7] {
                push(rng, [dst, offset, 300 + count % 5, count], slots);
            }
        }
    }
    // Overlapping source and destination, before and after.
    for src in [101, 105, 96, 113, 104] {
        for slots in [0, 7] {
            push(rng, [40, 65, src, 20], slots);
        }
    }
    inputs
}

fn vectors(method: u32) -> Vec<Vec<u8>> {
    let mut rng = Lcg(method);
    if method == COPY_OFFSET {
        return copy_vectors(&mut rng);
    }
    let slots: &[usize] = if X87_METHODS.contains(&method) {
        &[0, 2, 7]
    } else {
        &[0]
    };
    let cases = if method == MATRIX_DIFFERS { 8 } else { 1 };
    let mut inputs = Vec::new();
    for call in layouts(method) {
        for case in 0..cases {
            for pattern in 0..PATTERNS {
                for &occupied in slots {
                    for (index, &mxcsr) in MXCSRS.iter().enumerate() {
                        // Full MXCSR coverage on an empty stack, one mode otherwise.
                        let wanted = if method == MATRIX_DIFFERS || occupied != 0 {
                            (case + pattern + occupied as u32) as usize % 3
                        } else {
                            index
                        };
                        if index != wanted {
                            continue;
                        }
                        let mut buffer = fill(&mut rng, pattern);
                        if method == MATRIX_DIFFERS {
                            differ_case(&mut rng, &mut buffer, call, case);
                        }
                        let x87 = x87_state(&mut rng, occupied);
                        inputs.push(packet(method, call, mxcsr, rng.next(), &x87, &buffer));
                    }
                }
            }
        }
    }
    if matches!(method, NORMALIZE | NORMALIZE_LENGTH) {
        for (index, vec3) in FIXED_VEC3.iter().enumerate() {
            for &mxcsr in &MXCSRS {
                let mut buffer = fill(&mut rng, 0);
                put_words(&mut buffer[16..], vec3);
                let occupied = if method == NORMALIZE_LENGTH {
                    [0, 2, 7][index % 3]
                } else {
                    0
                };
                let x87 = x87_state(&mut rng, occupied);
                let fixed = call(16, 0, [0; 4]);
                inputs.push(packet(method, fixed, mxcsr, rng.next(), &x87, &buffer));
            }
        }
    }
    inputs
}

fn run(packet: &mut [u8]) -> u32 {
    let [method, ecx, edx, a0, a1, a2, a3, mut mxcsr, _, mut cell, status, tags] =
        std::array::from_fn(|i| read_word(packet, i));
    let mut x87 = X87Stack {
        status: status as u16,
        tags: tags as u16,
        st: std::array::from_fn(|i| packet[ST + i * 10..][..10].try_into().unwrap()),
    };
    let memory = &mut packet[BUFFER..];
    let eax = match method {
        0x14330 => {
            crate::ngi32::matrix_quaternion::matrix_quaternion_14330(
                memory,
                ecx,
                edx,
                &mut x87,
                &mut cell,
                &super::normal::TABLE,
            );
            0
        }
        SLERP => quaternion_slerp_15d80(memory, ecx, edx, a0, a1, &mut cell, &mut mxcsr, &mut x87),
        PRODUCT => matrix_product_1c540(memory, ecx, edx, a0, &mut mxcsr, &mut x87),
        PRODUCT_ALIGNED => matrix_product_1c620(memory, ecx, edx, a0, &mut mxcsr, &mut x87),
        ROTATE => {
            rotate_1ca00(memory, ecx, edx, &mut mxcsr);
            0
        }
        ROTATE_SCALE => {
            rotate_scale_1cad0(memory, ecx, edx, a0, &mut mxcsr);
            0
        }
        LOCAL_ARRAY => local_array_1cd70(memory, ecx, edx, a0, a1, a2, a3, &mut mxcsr),
        LOCAL_POINT => {
            local_point_1cf50(memory, ecx, edx, a0, &mut mxcsr);
            0
        }
        TRANSFORM_ARRAY => transform_array_1d280(memory, ecx, edx, a0, a1, a2, &mut mxcsr),
        NORMALIZE => {
            normalize_1d6f0(memory, ecx, &mut mxcsr);
            0
        }
        QUATERNION => {
            quaternion_matrix_1d830(memory, ecx, edx, &mut mxcsr, &mut x87);
            0
        }
        QUATERNION_X87 => {
            quaternion_matrix_17d70(memory, ecx, edx, &mut x87);
            0
        }
        // EAX is the second color pointer, reported as a buffer offset.
        PACK_COLORS => pack_colors_1d8f0(memory, ecx, edx, a0, &mut mxcsr, &mut x87),
        SCALED_LOCAL => {
            scaled_local_1dbf0(memory, ecx, edx, &mut mxcsr);
            0
        }
        SCALED_LOCAL_ALIGNED => {
            scaled_local_1dc70(memory, ecx, edx, &mut mxcsr);
            0
        }
        NORMALIZE_LENGTH => {
            normalize_length_1df50(memory, ecx, &mut cell, &mut mxcsr, &mut x87);
            0
        }
        MATRIX_DIFFERS => matrix_differs_1dff0(memory, ecx, edx, &mut mxcsr),
        COPY_OFFSET => copy_offset_1e5d0(memory, a0, a1, a2, a3, &mut x87),
        TRANSFORM_POINT => {
            transform_23fc0(memory, ecx, edx, &mut x87);
            0
        }
        TRANSFORM_DIRECTION => {
            transform_240a0(memory, ecx, edx, &mut x87);
            0
        }
        _ => panic!("unknown g_FastProc RVA {method:#x}"),
    };
    let words = [mxcsr, eax, cell, x87.status.into(), x87.tags.into()];
    put_words(&mut packet[CSR * 4..], &words);
    for (slot, real) in packet[ST..BUFFER].chunks_exact_mut(10).zip(&x87.st) {
        slot.copy_from_slice(real);
    }
    eax
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

// (RVA, index into vectors(RVA), EAX, packet after the call as hex),
// captured from the original DLL through the `ngifast` harness.
const CAPTURED: &[(u32, usize, u32, &str)] = &[
    (0x1c540, 0, 0x0, "40c50100000000004000000080000000000000000000000000000000a01f0000000000001fa84d5a20000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000005f48d4ffbfd628313f25444441db56944146e906bf7406eb3f91ae04c22a800fbf89d735bf72b765c0bc361942864e8cc15f48d4bf0000000000000000000000000000803faf8fce4042f9423db9e797bfc46d0ac0539e56be960f05befd818cc0385b91bf37e5a0c02a81cd3f813eef40ec8595bd5bc8ee3dfe61463e45215b40e0210e3fbfeb053d12065140496e394014a36b3e633354be6601dabe8da905c088bd8b3e47c3d3befa27ed401197513d3c65edbd6bff2ec0ce8d09c0d53a89bd30ce2440cf8ba43de28635bed9d8763d646c0fbd734c2b4036a7523e1df506bfd8f347c05765d63dcac2b1c0a153ccbd8c58dac07b3af9c09eed663d65f8c34080ceb73ddf6f8bbdb27bdd3e6927593eb4c9eabd83e94c3f0601acc0ad64a93e28fe8a4067cba93e9a51a83d3174083edc5f71bf8b795e406e813b3df559c440d022ac40ef975b3f82e4f53df959a94004bbb2be930aeac0d60ee3be3df8c5bd78dc59be77f50e3d6ad41d3ec1f86ebd2c7b073e9bbcaf403e49243d855f833d20cba63fff03763d52c16bbe8970f0be5440dc3da3af73c0a6d0b4c0cdaff5bfc88e79be87e3863f3a4b1f3f51e1a8bd7caa3140ab037e3f0e457ec015093ac070c70cc00fb47bbe22126cbe196b77bda4591c3fb3d89abf76461e3e5d8b113d18156f40979552bd0ab6f93ee12d9fbfcced44bfbb4e1a3ede74e6bea556613fc017033e"),
    (0x1c540, 4, 0x0, "40c50100000000004000000080000000000000000000000000000000a09f000000000000c7456aa228080000038000000000000000b8a7bafdbfb7c7b414aa010fd201c500000000006c5a81fdbfdb92135a7eaa53f3c5cf000000000060fee0fabf3f1e16769296c2ffc9c400000000001101c0ff7f00000000005e4be1ffbfa9a900c046685e405c44154096c452bf8490224267c631413da3c4c1297ca5c1e4ef8741f2036c42e82648415e4be1bf0000000000000000000000000000803f8ddb443d88472dc047c503befa41a9be11e9bac03c8ff2bf6b21ae3ece478abdd5acae3f3098f7c0cfcdd440e2e074c0d96a0a4064d6b9c073ae8e3f36a1ea401da7dac0d8fd73bf57e78e40ca5c5c40a125d23e8c02d2bf7bdc48bf9e277e3e65ea8d408018e540df31543db255dbbd693999c0b4b3573d83cb90bf067baabfad9631c0288861bf67cd8a3f9a6be13d31c6ca3ddc897bbe8b9b1ebe6e3b893df5cbd2bfd0ecd33defd95cbf823e52bef9eb35bd042582bf936caebfd608e8c03daaa23e78e6fa3e7777b83e6a6e05bdc1ca8d3f2c25443d9b5e00bd3e83c8c08551763d2015693fffc54fbe529bc640898269c0542aae3da39158bea64a603fcde1c63fc818053f87e518bf3a65d5405133443f7cd4c03dab25ffc00eff98be157b31be7091893e0ff64d40226ce5bf19fdfcbda4c3103fb33a40be7640103f5d3d77bf181f85bf9717ed400a501e3de1ffd63dcc9746bfbbf0ebbfdeae97bfa5487dbdc061da3f1f6ab840f2b09bbda95bf93df4f09ebfc367d6bd46eab4bfedbc4c4068f93fbfa70d363eda2e6dc07130efbe1c6fea40cbbfd73fae92a13e35ba123d1086c03d2f22b0bdc2691640399e273f44b28dc0d318ccbf16484bc0"),
    (0x1c540, 25, 0x0, "40c50100040000004000000080000000000000000000000000000000a01f000000000000eea80c1c20000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000002866c001c06ebaba3e54b3c1c14083ad3ef0634cbf06e3aabdbd98d641dd8446c01a61a940d61a8040b42d2cc0a5d57b3f892d8bc12866c0c00000000000000000000000000000803f8584bc4020ac4b40ff707b3e524a20bf8965313d54b1c6c0a36ce13fa6699540cd74533dc88fba3d87f039bf3af464c0517608be7c3b6a3eab6023c00efef1be156e503e70e86dc00f6190bf22dbe6bf19a049bea40a673db3d56b3d761f89c05d90f43e1856f4be97e27cbe0a9fcd40e102b840ccbee5bebbeb0a3fde6d2c40a5fba43dc078b0bd1f954140f2dfb43fa9be7a40f4f7a240c3c254404689e140edcfeac068f0d8bda79864c0da3d2cbf71f31c3f1c566fbdcb7aa13fae11623e352d733d105d783d2f0d30c0c258b73e39c18dbf4479afc0d3334dbe16a71bbf7d330fc0b85e6dbdb712323faad04d3e014820bf6c015cc0db0db8bd7ee92fbec502b4be60956a3e3fc93c3d92455b40c9a70b40948e81bde32846bfe67874bf0dbbfa3e08a176bfc750663f7a57bf3f91006b3dbcc040beeba45fbd4ef572c0557c203eb0216cbf4fc988bf62a6cd3f5972bdbde4374ebef3a1703db6fee8be9d6606c058b779bfd752c23e4ad2cdbd211d663d0c94f23dfb3fe9be1e35c8c0e5993140000222405f0d75be327b7bbfe920ac3d34750a40039fbdc08638b63f2d364bc0a8a13bbde718c7be1a4186bdb19dbabd5c7b06bf0bdfe53d"),
    (0x1c540, 29, 0x0, "40c50100040000004000000080000000000000000000000000000000a09f000000000000f617c2e2331000000c0000000000000000230794fbbf2642361e4d7341d9487c000000000007f3ccfe3fba145b57d11c7bfcfcaf00000000002b4ba901408ee62dab953c7ebbf064000000000000008000c00000000000dadda20240549b203e6fb5a0c05324e9bea9fd26c1cd2da641aa08b7c0eef1a73e64b0dfc10a4a1a4198ce61c0bce2f0bd185554bfdadd22410000000000000000000000000000803fb33779407619c3be5d4202c01860123f9764ff3f0a39bac0e1d497c0cc68ef3dbb8d4440dea7253fa5ede8c0c0c28fc01f5714bff2b934bfa9d054bff4e161bdc3a4423e46030240ed012dbd687aa1bfa79a0fbdda57a7bf7145b9401c800b3fcb9c4bbdaecb9140359ffbbe1027d2c02f4fbbc0c2b215403953b43f44e350bdd3953b3f16a1c2bd7de525bfb86880bfb794a5bdaa6a77be011a993e6cabaa3fdbaff23e7e2336c0c5f420c060dfde3e3f8ba03f921f3840c9b99e409478a5bee30a55bde6f2c1be0ded0540082bf4bfc75242bd7a7137be9152e0bfbceae1beebc64abd4eaf6fbd55ee113db0eb9a404f0b65c06200c93e59045dc0e4a1143ef303c0c0b6f87cc09d18263f58c181c0d7d426be4a6c34bd21eff7be0c3e863efbe124401e6fdbc0e58b473e004cab3e5fcf69bd3255353ee932f83d345f13bf0381ed3e86b2303e2d689f40a82b6e3de71ad43d1a5b7bbdb1ef883f5ca5ac3f0b011240ee62d63d75cd7abd5000f5c06fd7cfbe021eaabd7945b9bd84b0d63f13828e3d5620da3fbddbca3df8693ebff7248bbdea3dd93f41547c3fac202abe1b2463bdbe8a7dc005b3a4bda0081d407f23783fd25a14be093c29bd"),
    (0x1c540, 30, 0x0, "40c50100040000004000000080000000000000000000000000000000bb1f0000000000005d1bffc601000000ffff0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff7f0000803f3412c07f7856c0ff3412c07f1101c07f7856c0ff7856c0ff3412c07f7856c0ff3412c07f0000c0ff3412c07f0000807f0000000000000000000000000000803fffff7f7f000080001101807f000000807856c0ff000000c00000807f00000080ffff7f800000803f0000807f0000803f000080ff000080bf000000c03412c07f0000807f0000803f0000803f000000c00000803fffff7f80000080ff0000807f7856c0ff3412c07f010000000000803f000080ff000080ff000000c0000080ff1101807f0000803f000080ff1101807f000000407856c0ff3412c07f000000c0000080bf0000803f1101807fffff7f7f3412c07f01000000000080007856c0ffffff7f80000000400000004000000000000080ff000080bf0000803fffff7f7f01000000ffff7f7f3412c07fffff7f8000000080000000343412c07f0000803f0000004000008000000080ff1101807f01000000ffff7f7f000000407856c0ff3412c07f3412c07f0000800000008000010000000000003400000040ffff7f80000080bf010000000000803fffff7f7fffff7f7f0000807f7856c0ff1101807f7856c0ff0000008000000034000080ff3412c07f000080bf000000c07856c0ff7856c0ff000080ff01000000000080000000800000000000000080ff000080ff00000040000000c00000807fffff7f80010000000000803f000080ff"),
    (0x1c540, 175, 0x0, "40c50100440000004400000080000000000000000000000000000000a01f0000000000006c91e62a20000000ffff0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000ef44aa0240ec661f3f5b3515befeea27bd4516e540e0922dbdbfa8a440129fae404933f0bf14a4313d6340483f66aaecc08d3e4ebf884e99be4720cabefae0fdbf11fce03e3c86733dd0020f402cd62d408bcc51c1e2234c40bdce003ffa7b3cc0830dabbf4105d53eca630e419b22f9c1e9c716c2ef442a410000000000000000000000000000803f7b278ebe9ef664be656dc0bd80bfa7bfdfacc040b294df40696ceabfb44a49bd8376ff40062aeb3dad7934be280ff93d67a8863f9a8a6d403159423fdc00a0408ba6e2bf6eca5f3ff50e32bfd053dc3def1454c0823d62bdf9de1fc0047cb53f93d7f33ed677903f3d4deabd782d90be771297c06a4d9540c11db63e2c5ce2bf9b29f33d3ed27e3d855432be203c27c0ffc0813f525ad24089351cbf5441933da3bc2440a679e03ecd4403bec81f08bf87400abd3a04d9c05146cdbe7ccbc83fabb0d0400e0e9fbd153efabd70786dbe0fb1ea3e22ebdcbf1970283fa49a17bdb325c3c0762f583e5d60583d18e665bd9732a1be0aaf0540e1d270bfcc4e28bdbb3b4c40de7ddd3ea5cb823ec008d43e1fe56f3ff2efee3ea98ecd3ef487373fc31240bd469934beed9f023f68806ebda7e8dc3dda4da83d71c3c93e1ce6953dcbca76bfae2197c035fd04bd10ed3f3e2f5d323dc26835bd3991d43d440928bfd3834cbf16b7723d7d035b3db8eea6beb7627ec0aae00dc00118c1bd"),
    (0x1c540, 250, 0x0, "40c5010064000000440000008c000000000000000000000000000000a01f000000000000a9f636a720000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000002499f500c029f27ec07495de3e43c21c3dc682d6be6d7bc4bee8a53b3f27d0b8be5a0f90bff196273f9ca31e404b6ae93e2e3b76beb548824090c231bdaf348bbd425a15c0b9d4ecbfc47648bf531313bf9600353ffdbe01403874d3bd372af2bf2a02ecbf81cb61bd3883074041ba48bea6ef82c0d6d18c40e41316c0144e4fbecbfd41c198fd41bffb170ec1777fc03e0069213d249975c00000000000000000000000000000803f3cceda406b5413c0cedeff3fd55751bd3047dcbecfb02b40e267d0c0d9457a3d64f5293f73419ac03618933d1db2d23dd88ceebe572a42bfcac3a8bda1603dc08c01463d7bcfc6be9e7e353d655587be8087b1bfdfd4ef40b29cb4bf69d46bbeb4924bbd831e4d4006b2cc3dad61d8bf28d73bbe67d01a3e9a92e3c031c1f0bddc486b3d8b4e65c06e5272bdf5f6d2bed01b783eef3c6dc0824519bdf9469bbd04c4e940937fcb3fd6fff33e3d35a8bf78f5a440773a55be6a55ad3fc1859ebf2ca41f409bd13f403e5ad3be853cad3f2004d5bfffe804bd52626b3d899d913e5489f9bda36406bfa60146bdcd2c5bbfc8e76ebd8768f23e3a0c13bf51aeefbd7c13783eab58e7bd0e96b53e1526cf4070402d3f0fd9d73e22f3d73d19d89740a4e2afbeb3cd2e3f76b7bf405d484a3d18ae1e3e975ab33d0ab7e13de13acd3fcc964940bbe32c3dde05b6bfa5b3b1bdc0d0253f1f0d47bff2f7cb3d"),
    (0x1c620, 0, 0x0, "20c60100000000004000000080000000000000000000000000000000a01f0000000000007fb3714f20000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000009cf78e0240388f513ef44865419cf8ee3d71f0bfc00f421dbed315b13f93297940344d42c07c4889be917194c1fca5cbbf9cf70e410000000000000000000000000000803f0f33c8bf2285683d19429bc0a444983db3c707bd7669e0bf5d525fbd1830acbf97f4ae3e0a89043fe1e4bd40cc383ebfbb1d25bedef7ec3da5fd67c0c092e3be1fe7353df209c93ea9e0bc3df4b18abfc334b53d465333bfed110ec0684a6f3fa72a63bddaa745c07155a3bd1c50ce3fcb2c10c0ae1bedbe35affe3f10f7593d2fdf003ec2027e3e3963e0bf44b36d3ed32592be16f1873d7df58a40b83882c0b7241d3faaba693f012a473d6c7be13edb3f9bbf7e732540c504284060af9abf3f1b8a40926f74c0c9c90e3e944836bde39a0fc0e6429bbd0dfd6e4008fba9c0c7e2dd407ac1fd3d916252c0bcba0cbeeb56d73f4efff2bd55fe1c40b0bb8ac04f9bf23d6250d93e59141140e4711940f3935e40b6486abd9d28933e5891ebbfd76466404abccebe21ffad3d0c0e253dfb7195bd1ebff2c0e59bd640001ccf405f5f1b3f32a5193de942f0bf342f8c3f0311703f860232bf2d7890bfa8fb8bbde7aab73e1aabe93eb1ff02bd5c75bf3f0b91e640eeb201bf75dd8dbf50d0ccbe6f6725be026ee2bd7955753f8480c3c01312753f5670ef3fbdeb3f3df83990bef7b492beea8d1b3f41643ac0acf030be1bb49bbdbedabc3d05c33b40a0d8a840"),
    (0x1c620, 4, 0x0, "20c60100000000004000000080000000000000000000000000000000a09f000000000000276d27dc286c0000222300000000000000983cdaffbf1797805f8ac96813612b0000000000ffffff7e403ba803045e006953256c0000000000402fd3fcbf9fd9bbd4725a352329f7000000000074d6f9fabf00000000005859a2ff3fb137d9c0f6a7b4bedc61c8c180ea2d404ed9efbf9b6525c086b81c4172bf29418dac57c1d56b4bbf9c3aefc15859a23f0000000000000000000000000000803fed4360bd68d40740a72c1e40dac1104071a74f401c7aba3ecb4e4ac0aed5ecbe3521173f10c183402f219c3dc25cacbf39f516be441ddf40d387103f16eb7e3e7da731beb84265bfb7a620bdaa54634001fc4fc06c2580bddbe1e5c07eadfb3dc5f6243d60f9debd3fdd7dc09249213ec9db313e9432aa3ee37c2e3fe6bcb83d0d2f0a3e0885f73fc7e449407adbc5bf91b4d73fbce4fdbfeb78d2bd4eb9bf4055709e40b08509be4fdd5ebd62aa243e59a6c0c0e4db2f3ef3f5bd3eb642ce3d9dda4240589b433ed7e6da3f4a5685bf21d1cfbe0cb8883dfb13613f1ef95540e58d7c3e006628bd5f21a0be327fa33ee954ccbf3419653f03f3af3e867c7c3e2daaf4c0a8858e40e7acd43f1ac5aebdb151e1bf5c9fb5bd0bb3223dee6c9b3f754ff83f509a20bf6fa9e23d02c8cabd79e79dc084ea7ebf1374b5c0566a40bfbd9d783df8435dbdf736f83eea270fbf413675bdac9a593d1b56e8bfbe142d3f05b58a40a022173d7f7587c0d28407be095e3ec0d44ff2bf2379bf3d260cd73e4db5674048d674c00785463eba7eb3c0d17e34c0fca909bd2bfd42c08ef067c095beecc0f0fef0bf8f852fc0a2b5864099b8763d2449f4bf33027fbff661bd40"),
    (0x1c620, 50, 0x0, "20c60100400000004000000080000000000000000000000000000000a01f000000000000e177398720000000ffff0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000db288101406103d6bd4cc59e403b4007c05eb8273e25c496be40a75abf9ff1ecc07292c3bf29cf583d74ce7c3f43a75bbdc623c6bd6da815bfe8eec8bf27857bbf5a4091bf08e3b23ea79063415c3b1b40378309c1eca606bfebb591c1089c50c027655ac0b3804d3eda9f82bf5c354ebddb2881400000000000000000000000000000803f81884abdec47b4405ba24a3ffe734cbe450b56bfe0038840bf6542be1238ff3f49f87d3f14a562c0634d2bbe665322c08dd35d3f88df41c0477d9fc0fa99e1401161a73d3ca744c06b59e9bece1f5c3fd5a466bf30301fbecf85673de23838bed9e2054064ee4ebe73e6b03f367977bf1d9f91bfd8950ebf579f78becab40abea19d3cbe8c1a8abe7b14323d9effa53d65e223bf80b0523edfe9f43db2add43e69b1d23eb4cb92bf830321400653cd3dad8e0640282082bf6785423e9ac305be313e333fdca199c08bd3b53f6e13873df5c3c640d08407c0ef910bbd8296013df963ad3d043d633f93a4acbed6e020bd3da215bf787e2140772f3ebf6ac69f3ec142743f2c3d48bf9b96c5bf3e5b1c408549c84020ad623fff7d8c3f52f32b4089fa1ebe5442b5bfa3c9c43da6222f40cdd957c0c8b0b13e879dec3f3abd65be51aba8c07cecaa40ab5df2be0ed7424015736140702949bd0fae183e22c4803e1975703da4db3dc0b3721a3f7618f53f5d3526c018b7373e97cf8e3f0aa8a43d"),
    (0x1ca00, 0, 0x0, "00ca0100000000004000000000000000000000000000000000000000a01f000000000000dfe535d600000000ffff000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000005f3582bf3283963fe9883b4034bdc2be0347493d86c0bd3d2d1e5dbea86914c0e74079401a49823fb105373d5cc347bd0b87e6beee3085bd75436fbe50fee24098203abdd586fabeaf5c43bf848ed5bd13c8f34056ae623dbd11cec0f8276c3df7ca91bdeaabd3be41ea07bdacbe04bf1b2af13dbed897bd05a98ebfa08682bf7f89d3bed288dcbf0992a73ed4f3813e23cd623e26509a3d4d296a3d48bacc3f071915bfba02a93dd132c4bffccd8d3e2bd150bd8eb493bd95b23d40f062c53e8f99d0bfa2b92cbf99ecfc3f24ed7c3f335647bff6a5e1bedd648a3f98203bbe172bc4c08a4dcf3d61df543d4cf1373d3b7c56bd5ec415bd256075c0409350c09fed713d725eecbd292b333f747abb3f436312bdc6af753d6dc4c7c0e85afcbd2701a0be5a8c533ef1efe2bd9c28183d4b2b93be2e087b3db5b16ebf9017893eaf8558c0427748bdb94d933ec49b723e53f474be966d533dfd47fbbd386915bf379b69c02abf023f8164d73eec7383bd5bded73efe7fe0c045a7a23fe0ef133ebf61e5bf1204ae3d4954a6bf145117406309e0c066df37be8defbd3e884bcb4047f9a13efae569bf113ddb3e3cd38ebd6b95b5bece2ba3c0d540ca3e301c56bdcf81393de2044abfd93e353e649ade3d73a204be360520bf1dbb68bfd801233f571b8abdca0056bea179d73d8c468f3d7b50fd3e9e0b603e657e5ebe809cf4bd"),
    (0x1ca00, 45, 0x0, "00ca0100000000000400000000000000000000000000000000000000a01f0000000000008e0f079b00000000ffff000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000ee17bc06a3ff3c0792838411b9fbb3f226e55bf19177940a415ba3db36405c076624fc05df7b7bf18916abf97e1ff3f0a928e40e159d6c0cc299abdbb5a56bfde10bbbda54255bec013eebe1f74a4bdf232143da9f5e33df4c26440c3118e40468cc440edf6a33f68ebc9c0a75723bfdaf07540710aadbe1c81ea3ecba9043fae74a5bd3534513f10b888402fac46bec26bb7bd39b8a0bf440410bfd342163f166a4b407d1aaebfb819093fb7911cbeaa43d0be011f12c06cec4dbedbfca2be7e0cd8bfc5c9afbf60b07d3f3f2877be9218ac3ec95eb8bf94d930c0e3f78e3ee6fb20bd0d62efbe081cedbec78fecbf7a8a2ac091972ebfbc6b59bdeb53c2c04ed82fbe55032a3db0fcb13f4fe8564062399f4059e9733fe4427c40f33029beb641c2bd9dcd40bf58f2fa3dd751d43f4ac551bd2174ebbd0cff61c0fbaeb33e1ed849bfe5e0b83e009d4a405fecc6bf32ce7dc0e9575c3e3440e7be03eed540863bec3f2d5d3b3ea89c77bde7d7d4401af4d240b1b4f1c05ca67cbd0b0e08bfee0b83bf7562953f5091ac3d6f3468c002d7f43e79aa3a4084d1a6be132f46be56e91b3dbd1038c0f81a68c0f7212fbfea16fb3d41592a40ac61fe3e1b711040be73783e0588383da0d9fc3f7fc09bbdd253713f09e197bfd4f62fbf23f4eabd264b0ebe4de8cf40486d113d073064beba2dd73fd161bebefc30fcbf2bd8dd40"),
    (0x1cad0, 0, 0x0, "d0ca0100000000004000000050000000000000000000000000000000a01f0000000000006ff0fb0200000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000ef1fa5bd82cc61bef92114be04e34e40931248bdd676d9c03d40393e7884e43f777d89406abc063dc1c032bd2ca3a83d9bc4cebe3eb1e7be85a75f3d2073063eff8b41c052a9f1bf89382dbf5468223fd487cbbf5645a43fc011ccbec8364ebe876b433f3a3362bd51a97ebd7cd2bc3dab0b7fbf0eadbb40155148c0706ff63d0f3cc93d22fa8bc0193386bea4818c3db3e0bc3f76ae883e5dd3e8bd18bd8dc0971d51bd0a9e163fe1f5063ecc15ba40bb567dc0dedc9d3da59ea1bdc0bf76c01f301dbef2be1d3ea9112840f42e82bfc38d143e46d8003dedd2fb3d68176840a79333bddafcb0bf71a674bf1c6db53dcba5da3eae40ebbf3590a4c010646c402f68debfc2f7533f39d4db3e4470383dd3be2bbe16b6cac07df66cc0b84562bfb7cd2bbfaa4ffebf01bbb0c06cd88340dbf867bd7ed840bec5254abe605cfcbe3fe46dbe92a49bc0c97a2a409445a43fe37373bfe64723c00d3e55bd084841c0c7cbba407a960bbf9133e440bc573a3eeb4fb6bd4ea47b3f555fcbbfb0a88b404fa46cc062c5a13f59055d3ee4ae7abdf3ac9cc0b68d87bd9da98dbd581e0abed78d213f4ad125be2110783d0ceb2dbffbaa163e1ea438bde53c21c000493f3f5fa83bbe325ad340e9737cc034acb040036a98408687b4be2d392f40a8c881bde71361c01a005ac0b150153f5c9273bd0b0a1a3deed754bd75be843e503dfcc0"),
    (0x1cad0, 30, 0x0, "d0ca0100000000004000000040000000000000000000000000000000a01f00000000000095847c8100000000ffff000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001528de3d705a3cbf0f2b78bf221d28bf19fa65c0a49cb3bfb33f7b3e76818d405d8a39c0180891bf97ec5dbd0a2137bde19c5fbdcc90c4bebb9587bede0f3d3d2810614025782bbed05d4a3ff2a1cebfa9981540f409dcbfc3ac66c0466b0640ed49d63e6822ea3da72230bfda3ffe3d710d93bd1ca84abdcba4f03dae33a3c035e7cd3e10cf2fbf2fd7ec40c29a493f391bc73e440b75bfd39d01be1609813e7d2d41c0b810933fb71c88c0aa52a8c001e284be6cd35340dbb7793e7e8b413dc53c25bf608746c03f13543d9207863dc98103bf94a0f3bde312bdc0e65a3ac00d3513bf08d3d03fc7dae6bd7a59c240911ade40bc1275beebce33bf4e17753e5536483db0930cbe4f931a3f62e8b03d59cc13bde4c90c3ff30b4abdb6602fbe9d60a5be5869a8bdd75c8dc04a54193f21b707bf0c66033ffbe96fbd1ed7dabde5d3afbd00f4263e5f57a13d323d373ee9fa003f3487b5bf0389193d861a9d3e2db0903ea8d35ec0e7a2fcbd1a43ba3db1b72abd5ccd13be0b09bfc0eeca4f3d751595be50a8fa3e6f5f09bd0206c6bd790d94bd84d8a2c0138a5c3d568800bfbd23ae40f811f9bdf7acf53fea2572bd411cb040ac48fbbf1b2cf23dbef2f0bd05fb70bea0b02cbe7fab33c0d242cabd0904563ed4bdc93f230f04bf26aa96404dbb16bf4824bc3d077bf93fbafc4d3fd1e4c0befcd74e3d2b531abd8e4e1b3d"),
    (0x1cd70, 0, 0x0, "70cd0100200100000000000030000000400000000c00000000000000801f0000000000008f1268e200000000ffff000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000f02513f220855c019e9cf3da4bf4e40b306cebf769c0b405de962be18db84bf97a3513e0a6c81bee16b07bdcc13443ebb3cb340de8a7e3ea574dec0c09dd13d1f762ebef24c62bfa94737bef4eccb40c33387404646773eed68d3bf68b59e3ea7996dbdda4a07c0719c6a3d1cebb6becb0ba2bfae6eafbf35e66ebf10c2f6402f2e59bec205f43f398a10bf44aee940d3e4dfbe16a414c07d0c82beb863383fb7537f40aa1da03d01317c3f6cd6dc3edbde20407e8648bdc5fb01bd603a963f3f2ab2bf9232773fc9b0e4be94031dbee319c940e6b520be0dd4073e08e6963dc7d1873d7ae4d8be9129e5bdbcd54abfebb5403f4ed2264055b5503fb00615be4f6ada4062d318bf59bb7cbee4ec9a3ef3d2f3bdb67b98c09dbf3d40583c3fbfd71348bd4a9f7ec021860e3e0ce9553dfb90d23f1e5267c0e512d4c0002798be5feeb2bd32e8453fe9a9e13d346a58c0031051bd86f5b83f2dcf3cbfa866f6bde71941be1a4e1e3db146a1bd5c1093be0b70e7bfee0567bd7514453d509b043f6fb6dcbd0271ab40797c5c3d847b0abe13d1113e5623ff3dbd02debdf86441c0f7e333bdeaf08440416b0640ac4bd73d1b53d03dbeed42be05ba1cbea0637fbe7fc2b840d26d36bf0933763ed420a6c02316a7402605a83f4d5a3abd4837e540077221c0ba873fbdd1f3e6c0fc9ab7bd2b3a1ec08e09d83e9503943df07fed3f"),
    (0x1cd70, 15, 0x0, "70cd0100200100000000000030000000400000000c00000001000000a01f000000000000c0c54e9b00000000ffff000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000004073b1be9f4d9dbe723e60c0298bd5bd745a3abe43c34340c68fb7bf6d24603fe83a793e2761373e5a6cc3bff14f51be9c08f33f4b8bf0402ee8f8bfb51113bf90f7a1beafe5db3d4257b43db9ad4dbec47ba9be53547e3e964d8dbffda72bc03849cac037fbd8bd2a9f6a3e81c45dbeec53163d5b3e8d3ffe5fd63e45075f3de0cfe4bebfc1404012e491bf49b478bf1431063d6369c1c066bfe93f8d4f06c0882bb83e4759e940fac5493f119d793f3cb359bd6bf5c240ce0b113dd5a09ec030fcdebdcfe1ec3fe2e4253dd99e1f3d647a05be7302be4036e5c93e1d1b493ed8e1c740577ba9bfcae02dbea1d90d3f8c2612c07bb0623d9eeb454065de4a3f807c353ddf45c1bfb259ddbe696d4bbeb4579cbf831f65bd06bf6a40ad0a8dc0f2460a3f1a3c86c11c022ec0317ac340dcad54bf8b6f7d3f6effd1bff5bf9c3fd0504d3defeddebd8242e53ff91fc53d04c9ff3f93c0e740d64cc93d3d1eab3d78caa03f770bfd3e6af2f8bdc17e03bf2c4976bf9b32643f3e47d2bd85458dbe2079cbc0ffd9263d529faa3e89b6153d54cea440a3e5363da68ea23ecd553cc0c8fcb340877952bd3ae9b9be51e7f6c07cf88bbeabf9a7bf0ec323c0156f554070f514bd0f0ababf22705a3e19318640a467403eb38e03bd7684f33f5db199bd1803fd4097ab5b3d0ad4b340e1b306bfccbbeabfbbc419bdde726340a53cee3f"),
    (0x1cd70, 35, 0x0, "70cd0100200100000000000030000000400000000c00000003000000bf1f00000000000044683ef100000000ffff0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001000000000000343412c07f000000400000807f0000803fffff7f7f00000080000000340000004000000000000000c0000000347856c0ffffff7f7f0000807f3412c07f010000000000803f00000034ffff7f7fffff7f8001000000000000c0ffff7f7fffff7f807856c0ffffff7f800000003400000040000000000000803f1101807f0000807f000080ff000080000000803fffff7f7fffff7f800000000000000080000000c0000080bf0000800001000000000000400000803f000000400000800000000034000080ff3412c07f000080007856c0ff3412c07f010000000000803f3412c07f00000040000000400000003400000040000000c00000800000000040ffff7f7fffff7f8000000034000000000000803f00008000000080ff3412c07f3412c07f3412c07f0000807f7856c0ff3412c07f000080ff7856c0ff3412c07f0000008001000000000080bf000080ff1101807f000080bfffff7f800000004000008000000000c0000000c0000000c00000803f000000801101807f0000807f0000003401000000000000c0000080ff1101807fffff7f7f000000807856c0ff01000000000080001101807f00000040000080ff000000c000000080000080007856c0ff000000340000800000008000ffff7f7f0000807f0000003400008000000080ff7856c0ff3412c07f000000c01101807f3412c07f000000c0"),
    (0x1cd70, 60, 0x0, "70cd0100240100000000000030000000440000001400000003000000a01f0000000000006bfc666100000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000ebb38f3e4eb8dd405563bebdb0dcfa3d4f48cac06219bbbe59499e3ee42263c0f390a2c0b621acbf9d2de14058d2dfc0d7b1333f4aa5693d21d4e1bf0cdf243efb0ed9c01eb86fbfe54065be007d4b3d5f4c923d32ae11bee9b79ebf3420063d034ea7bd861b4ebe2dbdf3c0a87c143ee7370cbf1ad462bfb11480be5c8677bd0b6e8540eeeba0c075c2d9bd507165406f940bbe02b7803e790a953e84b17dbe138fefbf56c9f53fbd7088bef8fabcbef7813ebfeaf6823e41b950c0ac4131401bd16540be538ebe05e894c0a0b9edbf7f20973ed233754009410abed4d6be3f23546c3f262be03f4d48383e484d9e3f07904bbfba0d573dd1c1fcc0fc10673d2b388b3e8eef14bd95b14f3df05549bd8ff0d53ea2249c3e995bc73f2490fe40339dcebf935320c2179b83bf16e1b2c2176274bf8a18ac3d213f23c2e05b92bf30ffafc25ebf513e251f833e1f610cc207b105bfeaef9ac2295a55c074ddb1bf436a07c0c60a31c06d630dbfe86d5f3e27f8b9be5a178fbef1fecac09ceb5abe4b12a9402ec321bdb530e8bd908acebeaf5cb13d4262f53eb93cfd3fc4be0d3d53bb473d9688d1c0fda6a43f383c09bd37525d3e2a0acd408133ff3decf6023f5b85033efefa21be45e677bfe02282c0bff8cfc012afc1bd4903c8401434873f639000be66ba283d8d0e3bbf88deffbf4770dfbdfaf072be11cc323d3c167bbd"),
    (0x1cd70, 120, 0x0, "70cd0100400000000000000030000000400000000c00000003000000a01f00000000000087aea52500000000ffff0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000007ae85c0ba93be3dd18fa240fc86e63d2b3688bf8ed521bf955f1b3df02bf5be8fced3bea26af44099e926bd24c6ec40335beb3ff6e6b33dddb11d3d9809e4bda29639c01dac87c0a5111fbd08777240524a9ec0f635b13ccba30041c921d1c0bdab993b724f643d2968d0be749385bf43a84bbfc6305c406d51e23fe883833d2716d33d5a9d493df1cca73d9c6125be4b10f53e2ea9b1beb5dedabe9060753faf3a6ebd42a880c0b9ca73bdc4f4a6c0537913bf962ede3efd14ed3e38d20abf37f035bd2a1041be8181473eececc2bf5b0347c0fe60c33f45144ebee078b6bdbf563c40127536bd49119a4014eac53e63ce333f66e0f6bf8dfc56be88f4be3e478ed7befa760040119a46bd3c8c90bf6bfa013dce4c423ed5ed84be30e53e3fcfb621bfe2b5b2bdd93b0c3e6473974073a7ddbf3646a3bf1d0879bdd8ea244057f0f840cad1d4bfa1160ebd8c3f63c07bf5f6c09e6c4bbf656b783f80a533bfdf5a7fc0b26ae2bf694a53bfb490103d83048240066020c0ad376c3e28b5013d67161bbe9a204b3e31f746c0dc0650c08bf4b6be6ec0bbbff58ce13dd0b979c0ef4276bf82937240f93c38400442663d93e551bed62debc03d8b89be78535abe77007f406a63b0bfc13b5abf2ce2abbf9bf7123e3e48303f8552b9bf202236bfff6e67bd523050c0891344bd54870d3da34a3e3da6afc0becd02eabec8c573be"),
    (0x1cf50, 0, 0x0, "50cf0100000000004000000050000000000000000000000000000000a01f000000000000ef2a6c5d00000000ffff000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000006f5af03e02c5023d79c043be84ef603e13b5adbf56b7413fbd8637bdf818e5bff707bc3deac44640412fd63dac3f7cbd1bb7e83ebe01d83d05be263da097993e7f66c53fd2c1323d09773ebfd49469c048773cc024eafb3def421dbd48eb45c00796423eba5b46bdd1b7b7bffc8ee9bf2b9e5fbd8e1d023f9507afbdf0b364bf8fb62dc0a232f5409911e1bd24ced03e33c3af3ef62e9d3fdd5926bf989144bd17e844bd8ae6264061a43dc04cf2073e3b89cc3d5e6d423e25f50f40402488409f4a8ac07217b73e2990b4be749b0b3e4310ca3fc67837be6df934c0e80b26be27fec33d5a65f5bff1f410c09c696cbd4b7840bf2ef1753eb586024090e8683eaf227cc04270a5bdb9f2813ec4fc4e4053e14bc09676abbefdbc893e385a6f3d37d880c02ad8fe3d81a91a40ecf46b3d5b6b8cc0fea8394045bcffbfe0002c3ebf3e6440123dadc04939d23f14f20fbf633626c06628b63f8da43dbf887ce53e4776fc3dfa3ed0be11c2833f3c949bc06b62c1c0ce946a3ed595c03d306d36bdcf9e6340e27dfb3dd9636ec0647b033e730f8abf368e543e1db029c0d8720dbe57d8f7bdca9936c0a13eb53d8c47d0c07b5d30bf9eb4a5c06513be3d802dad3fdf42db3db2327d3e69725fbeb4989ec0836ce83e06a8433faddfe6c0283d2cbd67fef3409ae8bebe311f58c0dc0e9f408b5c6a3f6e08483df53431c0d041f5be"),
    (0x1cf50, 30, 0x0, "50cf0100000000004000000040000000000000000000000000000000a01f000000000000153be61200000000ffff0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000095deaac0f09e583e8fa532c0a255ef3f99d806be24e905403322243df601e03ddd101dbd98dc35bd17b7e7408a69e5c0614b9c3e4c6de0403bc84cbf5ea0dfbd6bb23cc3201cc33cb67aa34072fa45c02917e83e747673bf432fd240c60bfb406d70b5bde81696bd278d56be5aa860c0f15bb53e9ca4cf3e4b774c402ee42b3fb5dd113d90535abeaf91e03d4213793eb939b3bec497193d53c0573d96c91fc0fdf3034038258ebd3727f3bf2adbc6c081d0f4beecef89405b2a14befe5bb83e45d34040e02b24bebf6d203e12a0f53d4940f13f144ded3d63d5a53d663b8b3f8d9b21bf8807e33f4785bebefa01253e11a903bd3c4fa43e6be1b4bdce07e2c0d56ca33f3058e5bfcf8d673de2a0e8bfd92a6bbd649623be736e6d3f3661babd1d67e73fd8bd994057a779beca1cc8bea1e54abe8cc273c07b9cffc09ee7454065aa324080d8c2c0dff196bdb2153fbf69f929bfb473b13f838b9f40063b6abead566e3e2848f740678d25409a2b3d3d3186733ddc498dbe8b5b05406efbc0bff58ba7bdd0ac21bdef99cf3d82fea53ff9abf6bf04e5cbc0932cedbfd6c8973e3d6a0fbe78a6803e773703c06a2ed13fc18a66be2ce5c53e9b1e173d3e4370bd85117b3f20d5a63fff8572c0525b0a4089425a4054ea673fa351c73fa60a80becda1e33dc8d87abf87a5133f3a2511c051f34cbe7c9432bfabe5453d0ebfb03f"),
    (0x1d280, 0, 0x0, "80d201002001000000000000400000000c0000000000000000000000801f0000000000005f54264800000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000dfa365bfb21f2a3f697b953eb40df340835dd03e06e51040adf820be2882153e677fca3f9a7589403148cfc0dc2382c08b6d503e6ee53cbdf56daebdd026073defcb92c08288fbc0f9adcabd04ffdbbe937e9abfd6f210bd3d8c723f7860153e77a92c406af8573fc1cc3a3e2c3f59bf9bb0ee403ead0e408573c23f20cfd23dff374ac052656a3d89c4b6be5484e63da323113ea6b46bc0cd431740c812a6408797613d3a6f724051b5b93f7c6e843eabf7493d0ea911bd151d8e4070cbc9bf0fe82cc022b6233e19bf22bea49d473db34ce5bf762a9ebe5d1fe8401899cc3d9749aa3f0adaa5c0e101b5bdccb1d8bdbb4233bdded8e240a56a8abec01b11bf1fdc1bc0f27a94bea99d9740f44a7440c3f907c0465465beed1e7ebf68f34d3fa7bf073dda387fbd71b2d5c01c09eb3fcb913b3eae3c5f3d355c704010c00dbf2f14b83ec2b3e93f39605e40448ca1c0d32aaabd1632be3f7d42b23eb8212fbeb7f9ba3daa8bcb3f01c704406c7490c0dbe4b33e7ed4a3bec5f1383f60b8e4c03f90e2bf926010bfc90600bf9461c43ee3dfbc3fe6c365400d8a9dbe0824b5bec7f7c43f7ad2173f913febbebcf3ddc0eb3badc04ea08d3d552b1dc0b0047bc04f50bcbd6281353e5991c53ee4ca91c0f318f140b60959bf9df5183d58fae43ed7b9e6bf4a0d3140211c723e0c87a83dfb96f83d1ea039bee50816be00a5f5bf"),
    (0x1d280, 15, 0x0, "80d201002001000000000000400000000c0000000100000000000000a01f000000000000d04e869100000000ffff0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000050dc98c06f034a3f025ae6c079513040844c2a3d136e75bd561c1cbfbda78cbdf8c55dbff7d0cabfeaf99c4041e054bfac3c713f1b90a7bdbe06ff3d05ff9f3fa0e427407f4fadbfd2964f3d09489340d4317e4023f36540263e67bf4d3f26bd48d81d3d079fa7c0bad07dbdd1a826bffccb113f2bb738be8e62febe9588fcbef0403ac08fdfb3bda2471b3f9922ae4024ab00bf33fcab3df613a23dddfa23bd98be4b3e173190bf8a9b8fbf61d52c404c6f33c03be24f3d5ef263bf25b6c1be40f174409fb33e40726cb6be29e189be74b8263d4389b83fc69d89bf6dda9e3ee8782c3f2787053d5a5adfbef16590bd9c26eb404b11fe3e2eb68c3fb587a8bd90f53c3eafcb6ec04205cebdb9836f40c459253e539a3c4096db9a3ffdddefbed05a33c16d94b93d00cb35bf815a3a3decf10d3f5b4414c0fead953e45fd29bfe04db7bdbf27253d1212cfbf490a683f148ff1bd632fa94066cd923e8d05b0bd88695a3d477fdabefab3ac3e11b353bd3cd1b03f6b7b233eced95bbdd516ff3f30fac8bdcfc702c0e292e63dd974bcbf645840bd73482f3f3673ee3e1d51b8bed89f713e5721fc3fca4e843da16f453e8cc4a8bd7bb6fc3d9e397c3d65d4203d80fa9640dfab6840b28781be69c37540b4b586bd83e5bf3e06cdea3fadc0213f28aa4fbf67872ebd9addcd3d31903840dccb8abe8bf530bd6ecdd3bef535c8be"),
    (0x1d280, 35, 0x0, "80d201002001000000000000400000000c0000000300000000000000bf1f00000000000054be274800000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000ffff7f8001000000ffff7f807856c0ff00000080ffff7f803412c07f0000800000000080000000800000004000000034000080ff00000080000000347856c0ff000000c000000040ffff7f801101807f000080bf3412c07f000000803412c07f000000c0ffff7f7f000080ff000000001101807f000000c0000080ff000000c000008000000080ff000080000000803f00008000000000c0ffff7f8000000080000000403412c07f7856c0ff000080007856c0ff010000001101807f000080bf0000807fffff7f8000008000ffff7f8001000000ffff7f7f7856c0ff0000807f0000803f3412c07fffff7f7fffff7f80000000000000800001000000ffff7f80000080001101807f000000c0010000000000807f000080bf00000080000000347856c0ff3412c07f000000341101c07f1101c07f1101c07f7856c0ff3412c07f3412c07f01000000000000340000807f000000c001000000000080000100000000000040000000403412c07f000080ff010000003412c07fffff7f800000008000000080000080ff3412c07f000000800000807f010000007856c0ff000000c00000003400000080ffff7f80000000c00100000000000080000000c0ffff7f7f0000803f010000003412c07f0000803f00000000000000007856c0ffffff7f80ffff7f7fffff7f80ffff7f7f0000803f0000000000000034ffff7f7f000080ff"),
    (0x1d280, 60, 0x0, "80d20100240100000000000044000000140000000300000000000000a01f0000000000003ba9622300000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000bbc06b3dde3e753ea5989dbfc0715ebd1f3a4dc0f2400abda9ab76bdf4005cbfc337d03e467a44c0ed0cf7c06809c6c0a7dd64bfdabeadbe718096be1c7f4940cb8f8b40ae2223c0350a87c01096883f2ff2b83dc2f9e83e39ee383d44c2cebdd3e8f93f16d8febd7db01e3fb8b704bdb797d73faa91b33d0115b13d6c6ae4bfdb62fb407e3a793fc51f333d600e6dc03fee923e9226f93ec914b63e941717bee31d74bde6e9e73d0d78ddbf083ac8bdc71581407a581940910de340bc698740eb39cc404e86543e55d9da3fb0da70bf4f2e7c3d62c767be591f37bfe400ea3df3d6efbdb6af7c3f9d638cbf589015c0d757223e4a13ac3e216a95c00c7d073ffb14cf3d1e0652bfe536f7be00fb383f5fb2553e32dca13ee90dc53e347e3c3f0314dec0f2a121c0ed8fec40e48620c0e75dbcbe1ac2f8bf26b41ec0be258fbf2278a7c1eeb94ebf7538413e8e01753e804f51bfe8ca40c179e028bd848f433e13d56fbd56575dc0bda6de40f8b8a13ef72790bfea64ccbf414f5f3facdf32bf1bd7eec0bea167c005de313fa037eac07f861dbfd261ecc00997eb40d434f4bd231a963f2639633e4dfe73bd488baabf07b69e3ebafb33c0d1d788c0fc2ec8bd2bbe6d408ebdf9be952702bff0535d3d8fd68d3ea2d2963e993156bf246e833e33e381bef6ce083fdd79dd3d9831d13e1708a9bd8a867cc061c456bd4c920ebd"),
    (0x1d280, 120, 0x0, "80d201004000000000000000400000000c0000000300000000000000a01f0000000000005796435a00000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000d7f5edc04a19f7bf21b8c8c00c733640fb92b5be1e6cbabde56468be00514cc05f1095c032a24d3fe91b623d34344a3e035214bf864f6fbf2d61db3ea8d02fbf6fdbf141ce08f3bf3f448a41401a3942360090bf42a1e241620a55c19eb280c0dea650c102ab093f796e41bf84c5164013932d3d56fd33bfbd14e940f84efdbdf7c5fabeea6aaa3d419d89bdacd56c3d1b5564bfbe07933f050c8a3ea08db8c07fe4dbbfd2270bc009a55f3dd4ea6c3e23583b40265f7b3f4decd1bd48a1c33f07d4a83eba812bc0d1a5fe3efca4d7c02bbc3a3e8ea3964095d51d40f02999bd8fb4db3da2187fbd99bf054024a4813d33a16ec0f674423ddde76e3f98c7873d17a6b2408a8c6d406112f83f4c8853bf3b27673e5e73103d2543eabf401a32c09fc82fbe727d523e29be3cbd74f1c93e436e383dc63ec6c06d07d9c0e8c18ebf273c99405a8b7dc0f1e21ebe9c7ff5c04b967a3e2e775dbdb55428be905ee840af2079bf4256b2bdb9a04dc0c4d27a3f53bf493e96bc833efd4ae9bd3890ddbe37969dbe2a7e283d8117dc3dec8a923e5b09463dfeae1a3d450a51c0e0f6e03dbfbc183f12a30bbe496741401448893d6394933f66eeb7bd8db2b8bf8832b94047b4c03efa64fb4011b058be3caabf3d6b805abece1a253fd5639dc030e380bfcf9cafc0e2638bbdd91161bf6451aac073ed46bd36d4df3d1d3e2040d8a8a6bf"),
    (0x1d6f0, 0, 0x0, "f0d60100000000000000000000000000000000000000000000000000a01f0000000000000f8e38da00000000ffff000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000005c033dbe9664f1bedcc25c3f24a1663f337a5dc0f67959bfdd28983e9814063e178f4a3f8a617abe61e3fcbf4c25d8bd3b20b13d5e18083f25a43b3e40077abf9fd144be72f279bf29af5bbe742ee2bf438741bdc683b2406d88d6c0e84e54bd2765cf3e5aa0133ef1f31bbd9c5c153e4bcfa63f2e5c523eb5f555be908bdfbdaf69743d420b8b3fb9d1ec3fc44f163d5318fd3e964195bdfd0b4bbd385dbabd37ff01bd2ad317bf8168e13feca71dc05b82e43dfed3dcbf45eb6a3ee063d7c0bf450a401298653d49d8703f1405f8be632d01be66b3bebe8db38e3f883f7d3d475d633ffaf993c01141f6c03c0706c06b397bc0ce7f84bfd584b33e3090463fcf6527c0e29836bdd9c230c0644ebcbd73c6febd36d92bbe1d7ffa3fd8f521be577f34bdca14d5c0a17d43bd8c7a233d7bf4bbc09e5fe6bf65c2a83d8010d2bedfc92c40b20d6b3e6991b5bdb42bd83f83e366c006b31940ad6e273f2880ed3f676576409a23e83e311ef2c0dc010bbd8bb337c06e73df40f5a303bed0e45ebfef71bb3e82f62f40f943c83e049d003f93846a3fd640853d3d826ec078dee4c0770feabf6a269a40c1226b3e2c9d91409b763fc03ebb0c3f85293d3f200d1240ff5db43e5253f23d89daf14054a2aa3da3a97a3da682ab3dcdb9683ec8104dbe877d90bd3a1d78c0518b57c07c4cccbdab3d64be0e37cbbd15530e3f7089d0be"),
    (0x1d6f0, 60, 0x0, "f0d60100100000000000000000000000000000000000000000000000a01f000000000000eb7f1c1600000000ffff000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000006b372ebdce654fbed53225403066e0bf0000000000000000000000006484f8c0738411bd367fd3401ded213fd88b76bf571d443dca1a9440a1cbda408c70e6be7b72a6bf9ec5823f65f0bdbe80663940df273040b2d30a3d699fb63db4e1f940832121bd06d9c2c0ad5c62c02896bf3e678365bf9aa980be31ec943fdc77e3be8bb1b9bf6e59ad3ef5519c3dd0ba733eef4f8e3f823c5940f9d144bf04d3673d9342ac3dd6e68fbf3df09cc0787414c077ad183d6a2cec3ec17079bd2c935fc09bf4b83d3e21ecc08557b9bd2063b43dffbbb63d521985bf89e8c93f5458b73da3e7a3bda6a877c0cda76abfc826ba40879bdebf3aa363be5159b13f7cc26fbdab3b35400e1d1c4015014e3f705fe03e0f6c4ac0226abbbd19e30ec0a4719d40b310b93f761e77405d83243d18ad35c0974df8bf0a0e34bfe1a52540cc05e940bb86ffbfde4c5abea54ed340c0af9cbe1f602abff22e6940a9c11c40f41e0fbec3bddc3d46484bbded82e3bf68074cbda7c366bfda6c6a3e71567fbe1c5d603dcbd528bfaeb08340354082bd10544e3f2f98f740c2673bbd3984bc3e4460413fd3eebf3f1626713f7da6803eb83502c0b7fdea3daabf5340016ba73e6cc8aa3fdb2802407e48353fc5d553be604c1a3e3f14934092149fbec92af73d9435293de3a3d3bfe6b725400dee943d08381dbdc7fb853d7a067d3d91e3c6bebc47dd3f"),
    (0x1d6f0, 63, 0x0, "f0d60100100000000000000000000000000000000000000000000000a01f0000000000003030f36f00000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000b0fdae3e4ff595be62e280c0597ebf3e0000008000000000000000809d3203c0581318bdd7fef4404a8ee83f21a9a9400cb0a8c0fbab50bd1eb19040e5e5473e00de8b3d5f397dbd32b76d3de92c613f341104c0038b12c086340e3e2d02ab3da8fd603fe7c454401afdbfc0b12991c05c97b3c00b4b58c0ee24e4c075a779405012c2be6fc1653e020003be79bfc84084e23bbe130c1e3f5622a040bdf5a43df8bb2dbff74edebfea5fce3e410efbbfac9235401bee633dbecc83be050dc23fa09af63f7f8db03fd2bcadbd0936ff3ed4474d402311ae3e26c4843f4d0d8a3e484e43bd079d1240bab6a0bed15610bffca1433f2b9504408ea8cc3f95165abdf0768ebd8f9d7e3ea2ed9a3d99904d3e24416d3d339a73bff619b9bedd48b3c098b4a6bf17af32408a0104bd6103ba3e4cc532c03b400b3e5eb85b4025c43abe40a7aebe9ff1b03d7292b73e29cfbc4074ce104043a7dfbfc6237a3f6da8b940e8ee1cc02785bfc05a4085bdf113213e9cfc173d4bef08c02efc0dbdb5151dc0902bbcc0af89e83e42abb03db9f115bdc4ef6cc0533823bd96e14440fd2bf63f38fdaabe371f7a3d2a73f13f81882ebfec4748bd5ba24e3efe7300bd450b7a3fe003dc40bf6506c01238f33f49f8e13f14a576be634daf3d6653d6be8dd301be88df95bd477d633ffa99d53f11610b403ca7583f6b596d3ece1f90c0d5a40ac0"),
    (0x1d6f0, 66, 0x0, "f0d60100100000000000000000000000000000000000000000000000b21f0000000000005910bf2300000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000d9abe9bd6423f6c073974c3e3676e5409ae8a1130000000000000000ca012240a18619bf8cef97be7be543be9e9c534065db823d8055db3ddf4a233eb29ad54069bacc3db440db3e83f4ecbe0690ae3dada744bd28651fbe6706bd3d9a50a43e31676ebedcb6f03e8be4ff3f6ef00f3ef5fc473ed0694d3fef3256bd82c3713ef9accdc004f29c3d93d5b83fd65dc5c03dfb3dbd7803243e77f05cc06a9395bdc1ab1dbd2c92383f9be7573e3e78d04085c2fb3d20d235c0ff5e03bf5260db40898375bf5437b03da33aa1bda6df66becd72fac0c875e93e879e3fbf3aca02405154d0bf7c818440abee5cbd0e3472c0152c573f708e79bf0fcf4b3f2271bf40193e0dbfa4104a40b323d7c07615103d5d0e533f18bcf4bd9710a6400af5383ee160ef40cc84a9bebbf95fc0de231240a539533fc09ebd3f1f8310c0f2f50abfa9dc9d3ef47ddf3fc390cbbd46ff7dbeedcd604068d68a3fa74611c0da13c5be71d1a33e1c9cbc3fcb08f2bfae470d4035eb28bf1003673d2f7bf23dc2eeeabe395ff03e447fa5bed3812f3e169d2d3f7db17cc0b8c4303fb740c23faa2674c001a656bf6cc792c0db1be43e7e9f00bec540d1c060bb9abf3fb7d23d925b4c40c9c50dbf941411c0e3f673bee6ee5bbf0db9bf3d08872b3ec7fe39c07a2d533d91de303fbc06c1c0eb32473e4e2bc93d553a85c0b0c7bdc04f3752bd623cdcbd"),
    (0x1d6f0, 75, 0x0, "f0d60100100000000000000000000000000000000000000000000000a01f0000000000008c18a51800000000ffff000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000cae73c0fb91d33f1e5fda40e5bbd9c09a99193fcdcc4c3f00000000e96215be34cfae3f0331723d86a28d3d2d987740a89b883ee7cacb3e1a4baf3db11fccbd5c15363e0bb1acbeee5251bf75fdd8be5070dd3f6f873dbf020edcc07975624084208ebe1332ffbd561033bdbd0bef40f8d9b4c0f7d42e3dea2d49be41844b40ac90cfc01bd4e9c0be7a74bf05e3cebea078e1c07fd311bdd24a823f096c5ebfd405a7bd23b7f0bd26320b3e4da3b13d48ec893f07a39cbeba0407bdd14c5640fc1f553d2bfb9b3e8ed620be956cf4bdf0d4a8bf8f63c940a2fb4abd9946d2be247f2ebf33c0773ef607133ddd5e98bd98d20c3e173556be8acfb53e6179d53e4cc31bbd3b2614c05e66733f259a42404085d8be9f37453d722023be2905473d748c993e434d053dc691873e6d3e3c3ee88c82bd278b5c405a8ee23ef109723e9c7a38bf4b55e3be2e2ac940b56b723d9089d5bfaf4f26bf42b937c0b9a705bdc42d9d3f535eca4096cf653efd4176bd381b70be37a5f0402a41dabd81fe943dec45003e5b885abffe213fc045e1fc3fe0e1c43fbfabcdbd12c6f5be492e173f1463ae3d63f3373e66c1ea408d695f3d887d1a3e47831340fae7293e115767be3c25883d6bbf8a3ece4d32bfd5fa9a40308e8bc0cf4bdcbee2460abfd998c4bf642c82be730c7f40366793bf1db550bfd8b3063f572586beca821e3fa113d240"),
    (0x1d6f0, 81, 0x0, "f0d60100100000000000000000000000000000000000000000000000b01f000000000000b2028dc800000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000320c283de97d35bf342e92c00304d83d9ae8a12e0000000000000000e74d5dbe1af2c43eb19a6f3e5c5485400be44cbfeee945bf75a8eec0501f99c06f6a7f3d029526bf795075c0843f453d13c5a53d5687babfbd16babdf868663df717adc0ea94644041bf393fac8f6abe1bc7e2c0bed1ea3d054efb3da0e7c4bf7f7658bed2910a3f090794bed4e4a1c0230a88be2669ccbf4d6eebc0483b5bc007a6b73dba2b98c0d147bfc0fcde2b3f2bae1d3e8eed083f959767bef003a4c08fc6c43ea202013d99a1da3e241e5d3e33d3af3ff6fefd3fdde9f0be98e1edbe17f83d3d8ab6acbd6134e9404c429e3e3b99ce3e5e3dbdc02585ac404074db409f5a25c072e77640292052be74ebeb3f43208e40c6480c406d89e3bee85b63bf270e413f5a35afbdf184603d9cb956bd4b8886402ec1e4bdb516833d9038503faf329bbd4240193fb982c3c0c44c833e53f1d3bd9646f4c0fd4c1c4038aac04037e801402aa86c3e81398e3eec442abf5b7b963efe781c3f454c643ee050a73ebf4e873f120d55c049c9373d144218bd6346f2be66f8f2408d34344088ccca3e4786013ffa0ef24011529b3f3ce4adbe6b728fc0ce64413fd52509be30bdc5bfcfae0a3ee24dd7bdd9f3f73d64cbdfbd731f1ac0365e05c01d40043dd8c2863d57e8003eca690cbea1cef0bf8c97b63d7b6dc2c09e84f0bd65a3eabf807dd0bedf5286be"),
    (0x1d6f0, 84, 0x0, "f0d60100100000000000000000000000000000000000000000000000811f00000000000003e6af0e00000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000836da8bf06b5693fad8803bd28d2f6bf0000c0ff0000c0ff0000c0ffdc73503d8b7daa406eb52fbef5fd623ed076123defdb853e8258b33ef93d0040044f7440938eb63fd6c2dd403d1cb93f78b08abe77b9013d6ac889c0c15c22402c8f7bbe9bc08c3e3e7df5c085035b40201f72bdff47c13e5235d63d895410bf54d4523fa333f13da6842c3fcdd3413ec862afbe87a73abf3a3f58bf5145c5bd7cbefabeab07acbe0e796c4015ad8a3d701bfd3d0ff8a73f2286c3bf194f20bda4ed8740b35c893f76fa523f5daf76bd18e9693f975907bf0aaa3f40e1916440cc0123bdbb5259bfdea8313da5faea3fc06bd83e1fec1abdf24ae8bfa92d39bef49a8840c309f0c046248e3fedaef0be6843ff3ea7cf683eda08cd3f714229401c5909bdcba1253dae0c223d35ec34bf101069be2f24bb3dc283f1be39f023bd44dc89bfd33a56bf1602dbbf7dd288bdb871f4beb709203daa5b4dbf01577cbd6cc482bedbf4613f7ea45a40c58161bf6008d4bd3fa0693d92304c3fc996e93f94b180bfe3efacbee69376bd0d1ad83d08748e3ec707aebd7aa2cdbe91cf063ebc43a43deb4b9fbe4e70b8bf55bba9beb054febd4f60473e625125bd5921d3bfe41aa23df328253eb6d95dc09d8537c0584ad2c0d7c9d3404add1a3e21ac31400cd7c2bffba62e3e1e7058bfe598063f00f50c405f64353d32e6693ee98f69bd34186340"),
    (0x1d6f0, 87, 0x0, "f0d60100100000000000000000000000000000000000000000000000a11f000000000000285cedbf00000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000a83900bfe7d052bd1a996e3fb11597bd3412c07f000000009ae8215e7553c8c050ce483e6f4d253d021c853d792b8c3f845e30bf1358f0bd56fe15bebd21c9c0f8f70bbdf75a8fc0eafb93c041fa2b3dac8eb93e1bbaffbebe28b53d05b96b3fa0569cbd7f19833dd2d8a63d09a24d3dd4c350bd235d434026a0e1bf4d39e9be488a203f07a936bdba523dc0d142ac40fc9d363e2b6143bd8e04c53f95c29e3df032933f8f292440a209cbbe99fc663f24bdbf3d33e60bbef6f53cc0dd740d3f98f0c23f17bb09be8a9d37bf61ef80bf4cc1d4bf3b0cad405e145bc025705ac04063d23e9f7d69bf72ae5ebe293be1bf744af23f43f33a3ec6ffe4406dd4ce3ee82a38c02791893f5adc8f3df1ff523d9cf8a8404bbb4dbe2e58d4bfb5c1d7bd90e7be40af1574c042c78e40b95d853dc46b1dbf5384813d96bd563dfd5706bf38398540372bf7bd2a0f93be81748b40ec4388c05b6ef6befecf4d3d45b78f3de0bf7dbebff1243e1254483e4964dc401421b63f6399503e662f4fbd8dff4cbf881bef3f4789533dfa35cebd114d533f3ca307bf6b2538bfce7b24bdd5503bc030ec73becf119d3ee254b8bfd94e2f3e646af1be7332d9be3655cb3f1dcbfb3fd8d17abe57ab5f3dca508e3da18913bd8c16fc3f7be0633d9e5b753d658ed3bf806c46bedf753dbdb2c9cbc0691d073db447c4bd834f0c3d062f88c0adba2bbe"),
    (0x1d830, 0, 0x0, "30d80100000000004000000000000000000000000000000000000000a01f0000000000004f9e908120000000ffff000000000000000000000000000000000000000000000000000000000000000000000000005e24ffffbf000000000024dfc100c00000000000c9598400c000000000003106b700400000000000985fb2fcbfcf0dda3fe22039bfd9aa813e6416483f73eec7be36e1d2bd1de7a53dd83dc63f57273cc0ca9c28bfa165b1408c42a8bf7b1caabd9e67eebd652a413e80587f3e9839b3be94fc12405e24ffbf0000000024df41c08943a2bfc95904c0000000009afd88be31063740985f32be000000000000000000000000000000000000803fef1982be827e363df92b4dc00465b0c093ac0740d648f0be3dea8d3d7826edbe77b705c06aae713ec10a0d402c653abd9b9e813e3ec3583f8591c93e2055a3beff05c54052dbbac089c2d0c0546a6cbda3d10140a68af8becd2182bec85807be8725b6403aa5d1bf517313be7c14473dab6550bd0e3fb9bf15bbd44070d1d33d0f36933f22ace93e193db43da403df3eb37ab93f768038be5d7d0240185f973f9757da400a90aac0e13ff6c0ccd75c40bb300dbddeee473da588f0bec0a1b4c01faa4dbff2f0af3da99b003ff430fdbdc3a79f40462a6dc0edfca7c06839e23da74d73beda6e893d7170de401caf10bdcbff48bfaed2e1be35fad53f10c62abe2f6295bdc2a93abf39defe3f44f2fbbed358e5be168813c07da04bbfb8e76c3eb707c23daa413b3f0105b5c06c9ab7bfdbd2543e7eea23bfc50f7e40603edbbf3f5e4b3f92d6f6c0c904b8bd9447503fe38d7b40e69968c00d68063f086afc3fc785c7407a084dbe91fd22c0bc99663deba941c04e36ebc055c9213eb00aab40"),
    (0x1d830, 4, 0x0, "30d80100000000004000000000000000000000000000000000000000a09f000000000000f719e83a79500000affc00000000000000000080ffffe7cfef421a8c017db16c00000000005cfede014000000000000000c0ffff000000000061719e00c00000000000e120b1fe3f0000000000f01995004000000000000000c0ffffad0865402852eabd670ff9409ac5c63d3158ccbedcf3bb3f8bfd1f3e6e35273df57df4bfd0f6753eef5b934082d8e23df9bde9bf04cfcf3d930edcc0d64245bf0000c0ff420d8bbf0000c0ff0000000061711ec00000c0ffe120313f000000000000c0fff01915400000c0ff000000000000000000000000000000000000803fcd53e3bfc8e2623f8727d8403abf574051c5bebd7c3e26beab87e13f0ef923bf152d5c3d709b20be0f78f5be2206b34019cfc940a46da33eb3dc6e40767afabd5d2ff83d18697d3d97d904bf0a2a9fbfe111bebecc812e3dbbd2ee3dde28c93da57a9c40c0eb5b3e1f6c483df2ca37bda9ad42bef41a04bdc389b54046a495bded2ed2be68c3f2bea74f463dda888cbe71c2e2401cd9f4bdcb219bbdae8c99bf356c463d10904c3d2fa4c83ec203a13d39700d3d445ce53ed3ba7b3f1682c23d7d52ca40b8f147c0b789dd3eaadbec4001d715406c444e3fdb74373d7e24b2c0c501d33e608817c03f20d73e92b0dbbec91633c094313cbde36f32bee613be3f0d9af93f08f441bdc7874b3e7a224dbf914f00bfbcc3cf3eebcbd4be4ef06f3e553bfb3eb0d4a1bf4fe094c062d194bd59a17c40e49abdbdf3a80abdb659053e9d05b9bd58cae5c0d749d13f4a5dfa3d212c8b3f0c574ebdfb26c43f1ef0efbfe518b840007590bd5fe4e2bf3266b9bfe90ff3bd3498de3e036675bf8653d5be"),
    (0x1d830, 9, 0x0, "30d80100000000004000000000000000000000000000000000000000bf1f000000000000f291a9005f1500008ffc000000000000000fdb86ffbf220d075c192a5800a40c0000000000b3ef9cffbf00000000003412c0ff7f00000000003412c0ff7f00000000001101c0ff7f00000000001101c0ff7f00000000003412c0ff7f00000034000000403412c07f1101807f0000004000000080000080ff3412c07f0000803f000080bf000080bf00000000010000007856c0ff000080ff7856c0ff1101c07f3412c07f3412c07f000000003412c07f1101c07f1101c07f000000003412c07f1101c07f3412c07f000000000000000000000000000000000000803f3412c07f00000034000000401101807f000080bf0000003401000000000000407856c0ff000000807856c0ff000000c000000080000000407856c0ffffff7f80000080003412c07fffff7f7fffff7f7fffff7f7f3412c07f000080bfffff7f800000803fffff7f80000080bf00008000000000400000807f1101807f000000407856c0ff000080bf7856c0ff000000341101807f000080ff000080ff000000c0000080ff010000007856c0ff0000807f0000803f00000034000080bfffff7f80000000c0000000c0ffff7f80000000c0000000403412c07f0000807f000000c00000807f000000401101807f000000c03412c07f000080bf000000000000803f1101807f1101807f000000343412c07f01000000000080001101807fffff7f7f0000803f0000807f00000034000000003412c07fffff7f801101807f000080bf00000000000080bf000080bf7856c0ff0000803f0000803f00000034000080bf7856c0ffffff7f7f00000040000080ff1101807f000000c000000040000000c0"),
    (0x1d8f0, 4, 0x10, "f0d80100400000000000000010000000000000000000000000000000a09f000010000000b73b8ab538430000ffff000000f9ff00ffff0000ffffc1ffffffdfffffffffff26012203f3ff05feffff2601000005feffffffff2f16a747c2cd589d39b2000000000044b6d1fbbfd34cd82816eca1fe7db40000000000683d81fdbf6d04aa40e89a793f27417cbe5acc02bef12f49bd9c6849404b6b933f2e48febfb5f198bd9057ae3fafc53c3e42b75f40b98dc140c4db4b4053347d3f96adbebf00f9ff00ffff000037db55402aff01bf81a4cdbfecb3043d5b1e6840febf333e45e7dcbfe02f093ebfa1d93e1244153e499464401491c0bf6349f83e661ff3c08d2fc0be888b684047399e40fa2539be117de1be3c13e03f6bd5553ece6bc6bed580943e305c9bbecfc13d3fe24401bfd97e033f64da57bd73e2ac3f3645abbf1dfbfabfd841103d575b96bfca40753da1b96dbf8c8630c07b902dbf9e4b533f65beb83f80dc093edf25ca3eb2b9903e694da740b4b7863d83ff0bc0061f24c0adea36c028cc1e3d6741bfbe9a4fc33f315a9b40dc0d8bbf8b4f00c06e5fb73ff59f02bed0b0b9bdefcd9fbf82a2f040f9ff18bf042982bf93a0c6bdd6acda3f3dfe4c3e782a993e77ebd9c06a5270bfc15ed3bd2ca944bf9b129fbe3ea78fc085256b3d20d94fbfffb99f4052ff8dbf8996e1c0542ebfbda3c5cdbfa6ee8b3dcd35d640c85c44bf875967403a4909be51c73ebd7c5872bdabd99abf0e23b9bd154fab3e7055313d0fea6a4022d095be19114a3da4c7723fb36ed2c076e4b43e5d912bbd1863a5be978b28bd0a34db40e1934640cc1be93fbba4c43dded2503fa51c3c40c02583be1f5e62bef21475bfa96f5b3df4f49140c39bc53e468e9240"),
    (0x1d8f0, 15, 0x10, "f0d80100400000000000000010000000000000000000000000000000a01f0000100000007cd65f0b00000000ffff00000000000000000000ffff0000000000000000ffff0000000000000000ffff0000000000000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000fc8b502e2a77681a8e22eb0f9548021bee00051c8f9f7f31a207742e97e22f13216b971f32bc530ff3d3a63cddbae128967eee0017f1d31e875b000c5f95e61a00000000000000005db2000f2276b72c3db16f129d737a296f2cbf2029a17b1573786d1340495015c65dbe226d9acc01e5387f2f2547b912591a8028f125ba2199e609144ad10d252d76d909b5478e258db56717af8b9a2641c5862ab743d115c1199c0a535a4429959b7f23fc9d8d0d38c7c7003661ec142acd0a33811ad42aeab15c035b04142afb6d920744bd7f21de0d920bbce7c01311d2372848cab902134f982161ef2014668d27358bc5bd0186298d2e463fee19f773ad2311735d2839912f036b3b1335cd990826d2d644182ebad30dcc878e2fe152ff20d6347e376418972c73089715353333161a11b63ed75f540f57e17f37ca0e35039e2f3f3d8984571a7b76dc0f9df958346294d6337ebad108dc6b642ab047ca1c66832700b3750d3f81a51706048d5f15ab800f1e256ae2356747a239979dae0c2f50a205db8be9398bb5001d6c8d6039f2f5ed22ce0ef104ee93632e7fb0c531f8b57e310467303b91c65317d49a29253c14a30576483c347671962f6720e727c1d4ef302ca73a0e99f850283d553c0685fb032420b7d636feffec34508dde1489cc0c3854ecf427a06bbc2fa35cce2ccccb0935c5fa2637855f5d3c3997eb084fbdd00d"),
    (0x1d8f0, 20, 0x10, "f0d80100400000000000000010000000000000000000000000000000a01f00001000000053ed9dfe00000000ffff0000ff0c00540000ff00ffffe302000054000000ffff1dfe79fe5e03f8ffffff1dfefffff8ffffffffff00000000000000000000000000000000000000000000000000000000000000000000000000000000d3d411bd16d43d3d7d7c3940b813a93eb7435840aa4dc4bf01a1f2bf6c8600bddbce90bd7eb617bdc56b27be0000807f3f1a293dffff7f80c920a93effff7f7fff0c00540000ff000d44db3d0000803fc7c1dcbe7a14c9bd9199b7bdbc859abd000080ff4e0282c0552512c0b0b6873e4f5a4d3f62030fbdffff7f80e49ce0bdf3c29dbfb6ab59be9d2f2dbdffff7f7fffff7f7f0000008021f6bcbd000080bffb80bac00000807fe582b140ffff7f7f5fdea1c032188840e9195ec0341acabf030037c0862506c0000000c0a8162b400000803f1a7e26beb1b6abbf5cc03abd0b608bbdee35dabe7584bebf504bcfc00000003402a1b9be79ecb4bf842b283f13c133be5653583ebd7205c0f81462be0000807fea2059bf41db6c40acfbaa401b43b0bfbe1d42c0052ab2bea013b63e00000040d29d103f09a32abdd4d0efc0230685c026358dbd4dca7dbf48e77140076266c000000040d163a9befc4a37be2b2a3a3e8e3963bf9573c5bff02f104000000040a20e3abe7856c0ff240a5640ffff7f7ff6caa13fdd450ac0988ddfbe17b48b3f8a42074061504ac00000807f3b15fabe5e89da40256171bd40a002be9f962abd72f322be29bcd6bd74d7cfbe7856c0ffc614d33f6de5c33de80770bd27ca6dbe5ac15cc001000000000000344b04013d2e0d05c0b5f2eec09064f2bfaf6edf3d00000040b91e5fbec438923d"),
    (0x1dbf0, 0, 0x0, "f0db0100000000004000000000000000000000000000000000000000a01f0000000000000fcf987700000000ffff000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000008fbe183fa29a14bd995969bf2476ecbf334b07bef6163fc0dd21cfbf98b986c017f0103f8a4eb33e61ec4ebe4c9a183d3b11953e5e55213d25bd513f404c0fc08b88a23f820ab9bfb0e02bc07443313e439823bdc660f3be6dc1afbfe833123e270632bd5acdbbc0f13c14bf9c11c73f4b004bbe2ed9ae3eb54e56bf9010da40af2aab3e42d8b83eb93aee3dc4a47e405369a7bf965e81befd84d6be3882053f37e0103e2a40ff3f81f10f3eec9c90405bf3d83dfe90ccbd4584e540e028073dbf46f53e12a53abf4981f040149ac94063be033e6610263e8d6cdcbe88a4a5bf477e2ebdfaa60a3e110aebbe3c3c8abd6beacfc0ce7cd73fd55d38bf30957b3ecfa6d63ee2e58240d9ab3e3e642347be739769c036765ebe1d781abdd89a77bf57e0cbbfca01ab3fa1868e408cef88c07be5003e9e9cec3d65db473d80555c3fdf4ab040b29afe4069ba613eb4406cc083f4c9be0690e740ada729bd2865c03f67066abd9a506d3d3167a3c0dcb6213d8be47c3d6ef0e840f5fccc40d0690e3fef32233f82c35abdf9ac223e04f2edbe93d5553dd65dbe403dfbe23f7803053e77f0493f6a931e3fc1ab12402c92a93d9be714bd3e7869c085c2c0be20d2b6bdff5e90c0526084be89830a3d5437413fa33a7ec0a6df1fbfcd725fbec8758a40879eec3d3acacbc05154053f7c8135bfabeed9bd0e344bbd152c5c3f708e3abf"),
    (0x1dbf0, 15, 0x0, "f0db0100040000004000000000000000000000000000000000000000a01f00000000000040745c5900000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000c021323f1f2a2dc0f2708940a91b0c3ef4b012bfc327b7be46aa1e3ded7cabbf68b90fc0a7cd423ddaee923d71f0d9c01c2f56bfcb7fd0beae52c3be357ac9bee4d6d73da517bcbd6ede37bf395e6a3f4472f1bdd3d8dcbe1608a53e7d202fbdb8677abdb787713daac1a43f018510bf6c1addbddb52bcbd7e6ae5bec58fd1c060be983f3fdeea3d925610c0c984033e94c7a5bfe30d53bee619dabf0de8c9c008eae93fc705573d7a8816bf917ddec0bc19ecbeeb2989bf4eb60c3f5549d53fb08a483f4f1e903f62f70abd598f203fe4b064bef3c64a40b6dfba3f9dd354bf5840e33dd747b4bd4a43353f21da2c3f0c2dd8bffb04083e1e36d6bfe5a64dbf00abbc3d5fa2a5be320cd1bfe97dcabe342ea3400304b540865904c02de3683fa86aab40e74d8a401af20dc0b19a243f5c54b6bd0be4c9bfeee99e4075a8733e501f5abf6f6a4cbe02950f3d7950cac0843f963d13c5423e5687b3bebd16df3ff868c7bff7179a3eea94edc041bfae40ac8fdbbf1bc79fbebed103c0054e40bea0e7c5407f76e5bed29133c00907a9bfd4e4323d230a65402669853f4d6e50bd483b7cbd07a664bfba2b6140d147f4befcdedcc02bae1a3e8eede13e9597ecc0f003e53f8fc611bfa2026a3d99a1af40241e2e3f33d34cbff6fe763ddde915be98e1cebd17f8aa3e8ab635406134de3f4c428f403b990b405e3d563d2585f1bd"),
    (0x1dbf0, 20, 0x0, "f0db0100040000004000000000000000000000000000000000000000bf1f000000000000c3fa1d2900000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080bf7856c0ff00008000000080ff000000c000000080000080ff7856c0ffffff7f7f0000803f000080bf000000c0000000001101807f000000801101807f7856c0ff3412c07f7856c0ff000000340000008000000000ffff7f807856c0ff3412c07fffff7f8000000000000000c000008000000080bf01000000000080003412c07f010000000000008000000000ffff7f807856c0ff000000800000803f7856c0ffffff7f7f000080ff1101807fffff7f7f3412c07f000080003412c07fffff7f7f000080bf000080ffffff7f80010000000000003400008000000000347856c0ffffff7f7fffff7f801101807f1101807f01000000ffff7f7f0000803f7856c0ffffff7f7f00000034ffff7f80000000c07856c0ff000000003412c07f000000800000000001000000000000347856c0ff1101807f000000c0000080bf000080ff0000807f0000803f3412c07fffff7f80000000807856c0ffffff7f80000080bf0000803f010000000000807f00008000000000347856c0ff00000040000000c00000803f0000803f0000800001000000000080003412c07f3412c07f000080ff00008000000080bf000000c0000080ff3412c07fffff7f7fffff7f800000807fffff7f7f000000c0000000400000803f000080bf1101807f1101807f1101807f0000803f7856c0ff0100000000008000000000c0000000c0000000c0"),
    (0x1dc70, 0, 0x0, "70dc0100000000004000000000000000000000000000000000000000a01f0000000000008fd588ba00000000ffff000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000fc5cbbd22ef423f19a4ee3da43e603eb3794bbd7673bc3e5dd4873d18ca06bf97c6a43d0a33ac3fe1867dc0cc7205bdbb0f5f3fde41ca3fa5bf20c0c06c91408aa095410c625dbfc8b6bbbdf42b39bfc366ad3f46dd39c0ed13df40686458bda77c95c0dad17f3f717753be1c0a4c3fcb9e8ebeaee5c44035f16f3e105166be2f717dbdc26cfdbd39c514c044ada23ed3d7de3d16fb583e7d7724bfb8d299bfb7f62bbfaa64d63f01cc073e6cb5353fdb31fe407ebd173fc5c6713d6089253d3f2df33e925976c0c9abe33f94c21140e3ccd0c0e6ccd6400dfff03e0815903fc734693e7aeb3cbf91844340bc74d73febc83ebd4ec99fbd5540dfbfb015343f4f2d68bd62ba7dbd59762640e46b3bbff34534bdb652b0409daa9d3f582b40bed7360ec04a6600c021a16f400c48863ffb63a1c01e097abde55d313f00f6363d5f71bd3e328f003fe924e63f34a9143d03437a40868ca2bd2d7a433da8156fbde7fc1bbd1ad5adbfb121353d5c2fd7be0b0337bfee7c833d751f213d502a93bd6ff993bf02d82bc079b76bbf847a523e13c45340567a2a3fbd6d3bbdf8d3213ff7865340ea3712bf4106fdc0ac2a9f3d1ba6503dbe24d9bd0585a7c0a0b26dbf7fc54cbfd2946cbe092e4040d4df694023c9b13d261c05c04d851e3e48669dbf07d5b5bdba8e3a3fd14e7040fc39733d2b4d7fbf8e00d840958efdbdf08eab3d"),
    (0x1dc70, 30, 0x0, "70dc0100000000001000000000000000000000000000000000000000a01f000000000000b5e4afe500000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000354815c010bcf53e2fe0e740c20f9f3e8a24973e4b0f39c16c16d2be164efbbe7dae743eb89d16beb745e4c0aa67acbf01f397406cb01140dbf02bbd7e7004bfc5dd48bd60b43b3d3f5cb5bf92bc8c3fc9b2f8be941d6dc0e36bb63fe6df593d0df6aa3f08a0eb3ec743f13e7aae1fbd916bf93fbc2f1e3feb4758be4e3c853f5517d83fb000813d4f1c723d62ddb83e593d99bee486d9c0f3a4fd3eb625c43e9d61b1be5876aa3ed705d6404ae91fbf2148bbbd0cc367c0fba296be1e3c08bee5f43b3f00a1eabd5f20ffbe3272103de9ab263d348425bd0362173d861ff7402df1203da82098bee78b133d1a18bac0b188063e5c6a83bd0b02783dee6f6a3f7576adbe50955d3f6f68fdbe027b40bf79fee9c0841506bd13a3b43d56cd6fbdbda4d23ef89eb93ef7d56a3dea3a3bbd412dc43dac25463d1b65cdc0bed7c83d059c253fa0ddfe3d7ff44d3dd2f735c00935ecc0d43a704023684640262f6bc04d7cdf3f48f1d3c007e45cbfba5130bfd1359d3ffcf4c43e2bcca73e8e73804095655dbff079b33f8fc4913da2e89dc0994ff63e24f498be33b1fdbff64466c0dd77a0be9817ec3d17b62a408a5ce6bd61a27abd4cd8d43d3b37d8be5e432ebe25d34dbe406aa0be9fd8a940724de53e294e113f7441753d437e4b40c60e9ebf6d972ebde811c740274cd5be5a5b6a3ef17205bd9ccf0a3e4ba6efbe2e47af3d"),
    (0x1df50, 4, 0x0, "50df0100000000000000000000000000000000000000000000000000a09f000000000000e40a9a40182c0000080000000000000000e40a9a01400000000000c8e78b01c087686b7f3a0cb8b551ae00000000007c13e5fe3fab58f0e80e96aa7c152600000000007040ea00c00fd9f06622f39c9f19d80000000000a4e2bcfc3fab1e4bbfe0dc1b3fdeb0fbbbba0541bdd159aec0fcc87b402b90e8bd8e6762be95c90e3ff08d8dbf8fc89cbda21c45bd99f3abbe2448aabd33f5d640f6b806bedd5b7e3f98ab083d173a96be8a10f4be61c6e4be4cac90bf3bfb59bf5e375dc02537e8be407ecfbd9fdc05c0728129bf29f23fbd74952bbd43c2053fc682abbe6d7b953de8a5d8c027d0b13d5a0fb5c0f19608c09ca30bbf4b6a72bf2e3b6bbfb54873c090c2ee40af342440425a5abfb9d4ed3ec47655bd5313bc409600cabffdbe12bf3874303d372a2bc02a02d13f81cb0240ecaec13f5bdd023dfe72294045fea83de05a10bfbfd0d83f12a7c440499b3e3f14ec1c4063e8eac066329f3f8d268f408816d53e474803bdfae854bd11647c3f3cce473f6b541c3fcedef4bdd557423d304799bdcfb0443de26795bdd9457bc064f5b640734143403618283f1db2e3c0d88c4b3d572afbbdcac38dbea160debf8c0173bf7bcf8fc09e7e6ac06555b83e8087aebfdfd4c8beb29c393f69d4ac3fb49218be831e36bf06b221c0ad61a93e28d758be67d013be9a9208c031c1513fdc48d8be8b4e6e3d6e52e7c0f5f643bfd01b3540ef3c863f8245debef9461cbd04c476bd937f74bdd6ff88bd3d35b93e78f581be773a0ebf6a5512bec1853fbf2ca4cc3d9bd188403e5a883e853c5e40200452bfffe8ddbd5262f03d899d52c05489463ea364efbfa6019b40"),
    (0x1df50, 100, 0x0, "50df0100100000000000000000000000000000000000000000000000801f0000000000000062ca2000380000ff3f000000000000000062cac13f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000043c5373fc6a9e7bf6d76adbee86492be0000000000000000000000009cd299be4bcd64402e42ac3fb5a38a409061e0bdaf4743be425180c0b95fc5c0c485293d53d6fa3d96e7abbffd7915be38f3d5c0379dac3d2ad9b53e81b6cbc0ec9d97c05b009abffe39483e4519833ee0b9e540bfa3883e125ec4bd49e6243e14bbb03d636be63e66d9163f8da1acc08855563d477badc0fa7fcb3d110facbd3c7d55bd6b37083ece656140d5328fc03066c23fcf43353de2dede40d950a03f64847a3f7384abbf367fa53f1ded4bbed88b98bd571d7e3eca1a06bea1cba43e8c70a8bd7b7200409ec5144065f0274080661b40df27aa40b2d33c3d699f4040b4e17bbf8321bb3e06d914bead5c8cc02896613d67839f3f9aa9723e31ecde3edc77a53d8bb113bf6e593f3df5518640d0bad5beef4f883f823c0bbff9d1cebe04d369409342c63ed6e6613f3df0463e7874b63e77ad52c06a2c5ec0c170c3bd2c93a13f9bf492403e217ebd8557a3bd2063163effbbb0c05219b74089e8d3405458b9c0a3e73d3ea6a849becda714bec826dcbf879b98be3aa3553e51597b3d7cc2b140ab3b0f3e0e1d2ebf1501b840705fc23f0f6cc4be226aedc019e3183ea4711f40b310533f761e49405d834e3d18ad573f974db23d0a0ea6bde1a5ef3ecc052b40bb86593dde4c6c3fa54e3d3fc0affe3f1f60a4c0f22e9b3da9c1a6bff41e113e"),
    (0x1df50, 115, 0x0, "50df0100100000000000000000000000000000000000000000000000801f00000000000040fc9f402d09000080800000000000000040fc9f01400000000000000080ffbf5836249ed7c584004aa9000000000021089800c00c831db2fb6251d61efc0000000000000080ff3f00619c8b5fe0051b32320000000000e96b9bfabf3667e53e1db57abed8b328bd5725403f0096193f00c84c3f000000007bfa1e3e9ead51bf65b82fbf808e303ddf2f2dbeb23b14c069e72040b4898fbd83a92abf06c1ee40ad240d4028be1b3f678b033d9a11b7be3134c840dc1f2ebd8b3974be6e41d6bdf5192040d0e2d4c0ef576dbf82a4dc3ff91961bf047b87c093ca3740d6ce553d3db8193f789c9ac077b5583e6a945c3ec1b81e3f2c3b74bd9b7cb5403e09ef3e851fcfbf208b7fbeffc3773f528102be893098bf5400e13fa36fb140a690d7becd6fb9bec84e6a3e87a3403d3a0b8ec051a1c8407c6a4ebeabc3f3bf0e05794015c9f53f7087153f0f74edbf22d2b23e192b8f3ea41951bfb398483f7606713e5d4b454018d50f409755fc3d0a7698bfe1edae3eccad91bebb0e80c0de34913fa5168d3dc0d7bbbf1f682fbdf296da3ea9094f3ff4c6cc3ec3456ebe46305fbeed4ad6c0682f5040a7cb8cbddad408c0719efa401c05d3bdcb5deb40ae9894be35084e3d107cd7be2fa05ebdc2cf263d39cca0c04408093fd37653bd160e9fbe7d6e45bfb85d3040b705b340aa27ac3e01b394be6c70e7bfdbb0063f7e30203dc59d313f60740dbd3f1c5c40927c843ec9728dc094ddfa40e32be93ee69fed400db62bc0086075bfc703f0bd7a6e8f3f912b263fbcefe3c0eb07e3404efc904055d770c0b0c0c2be4fdcc840629d204059fddd40e446d73ef36460be"),
    (0x1df50, 124, 0x0, "50df0100100000000000000000000000000000000000000000000000811f0000000000000000c0ff0c0400000220000000000000000000c0ffff0000000000bcd8b8ff3febdc08694ecddaac55740000000000b0b999fabf4f8169d662fe06ca59ea0000000000e44fc9febff3d9c035b6d6cb169d5e0000000000584fda00c011a4a63f3c0e6dbd6b94003dce1e0cc00000c0ff0000000000000000e2a780bfd985edbf6435043d7381af403658a7be1df259c0d8cc4c3e576a8bbfca0361bfa1a0183e8c41e8c07b0f843f9ebed13f6595763d80c7d7c0df1461bdb2dcf4c06914af3db4d2353f835e323d06f2f03dada12f3d2817aa3d6710343e9ad2abbd31019cbddc889dbd8b8e723f6e929e3ff53612bed05bae40ef7cae3d8285e93ef986ae3f040464c093bf80bfd63fa83f3d75cf3e7835a3be777abe3f6a9585bec1c5193f2ce4613f9b119dbf3e9a0f3f857c3cbd20441b3dff28163d52a2cbbd89ddf4bd54c903bda3a40b40a6418abdcd6cd2bdc8277dbf87a8abbf3a4c7b3d51ee3a3f7c534abeab9894bf0ed6013f1566aebe7080033e0f19b9bf223348be1918cb3ea422cabfb30d843f76f793bd5d8811bd18ee3c3e979abc400af7593de17ae840ccd62bbfbb232a3fde45123ea5f3e03dc0108c3d1f4df83ef2374c3da936ba3ff40f2c3dc3fa5abe4661023dedc7a5c06888a7bfa750f23dda952ebe716b4b3e1c6e9bbecbb2ee3daee91dc035258dc010f5993f2fc5f4bec2b0843d39398bbd4491de40d36b413d167f523d7d2b68bdb8f6413eb7ca0d3eaa28c63d01c04c3d6c196ebfdb4533407ec1c13fc5faabbd602d52403f818f3d929dde3fc91f47bd94a6d63de360283de650c13d0db3f1c00839d1bfc70810bd7aaf2d3f"),
    (0x1df50, 127, 0x0, "50df0100100000000000000000000000000000000000000000000000811f0000000000000062ca2000380000ff3f000000000000000062cac13f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000d4b85f3d23cea3bd265dcd404dd2afc03412c07f0000000000e8215ed1ebb7c0fc32a4bd2bf231bd8e61283e957b3840f097173d8f4a1bbea2b6fd3f99c567c024f25f3e3397cc3df6f20b3fdd4dde3f98f553c017fc64408aea3f3e61d81abd4c96fbc03bdd83c05eb1893e2569463e400884be9fdeacbf729bf03f2944b8bf74bff33d43e46bc0c63ce7406ded3940e86f9e3d2712b9405a69dfbef1280b3f9c0dd9bd4bcc9c3f2e351e3eb5fa253e90cc6d3fafb6934042f44fbdb9a642bfc420503d53b5b2c0963adcbefdb01b3d38be90c037ec8ac02adcf93d81ddf13eec9891c05bbf4d3dfeec823d453050bde0e4793dbfd2303f12c1883e49ed0fbe1416eabe630a123f66eca7bf8d989c3f88e0ef40478a5bbffa429c4011f6f73f3c38ba3f6bb6a7c0ced814bfd5097e3e30510d3ecf32a5bde201483ed917e93d649f763d73e3babf3652c73f1da4953ed8d6403e57ec6bbdca9d93bfa172063d8ceb27bd7bb17bc09ef8703f6587a84080114dbddfd651beb2b67a3d69265740b4bc6a4083409ebe066cf7c0add39fc028a1c8be67123d3f9aec6c3f3153c63fdcb26fbf8bb05ac06e4cf4bff5a808bdd0251ec0efbe57c082df4dbdf918a3bd046efbbf93216dc0d63935be3d2714be783f0cbe77fc8fbd6a2f7540c197a0bd2c8ee63d9bb395bf3ed43b3f856e173e208ea540ffea973d527caebf89efd53d"),
    (0x1dff0, 0, 0x9, "f0df0100000000004000000000000000000000000000000000000000811f000009000000a454c13500000000ffff000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000008ff230bea23e87bd99ad93bd24ba8abf33bf283df6fa2940ddb59440983d87be17a42f3d8a727ac061c0433d4c5eff403b05e5bd5eb9e83d25d1493e405020c0ace7537aa23e87bd99ad93bd3d28be7f33bf283df6fa2940ddb59440983d87be17a42f3d8a727ac061c0433d4c5eff403b05e5bd5eb9e83d25d1493e405020c0af5ebdbd427cdd3fb98e22bec4e89e3e53dde2c09642bebffd1846c03806283f379469402a64383d81c5ce3fec60393f5be782c0fef4a5c0459847bfe02cfa3dbf7ae4401249183e49d5894014de8abf63326c3d66f42bbd8d0001bd882879bd47320440faca9cc011de2ebe3c00f43e6bdec640cee0193dd571ef3d30993f3fcfda623de289593ed9fffc3f6467e93f730bbfbd365aed3d1d0c34bdd81e3c3e5794de40ca25d6c0a15a17c08cb3f33e7bd984be9e00d8bf65ef133d8059b140df7e99c0b23e8e3e690e85c0b484afbe83684cbd0674bf3fad3bf8bf28e9b5c067baf93d9a74713e313bb13edc7acd3d8bd84d3e6e543dbff510eebdd06d34bdef6629bf826763c0f9006bbf043692c0934945bdd6411fbe3d8f26bd78876b4077a496bd6ab7bb40c17fe5bf2c56d63f9bdb723e3edce6bd85d676be20d6edc0ff92f33d520446c089d73740547b86bda3ae1a3da6c3c93ecd06583fc8f9213d875236bf3aeec1c05128dd3e7c452340abe284be0e9831bd1540e7bd7092423f"),
    (0x1dff0, 5, 0x5, "f0df0100000000004000000000000000000000000000000000000000809f000005000000f18b90fb00000000ffff0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000068e47d3fa7fcfcbfda51c1be71f7a63e1c8a09bfcb1eae3dae65debf3571bb3e10d1bbbe2ff1543fc2ec6ebd3945d8bd442d103ed357eebe167ba2be7df7dfbf68e47d3fa7fcfcbfda51c1be71f7a63e3bb7af70cb1eae3df5fdd2423571bb3e10d1bbbe2ff1543fc2ec6ebd3945d8bd442d103ed357eebe167ba2be7df7dfbf089575bdc7b490bd7a6b3ebd9104d7bfbcf4d440eb481ebe4e49f94055c0ea40b095493f4fadff3e623a2f3f59f6a940e4eb68c0f3c583bfb6d2b9bd9d2a193d58ab05bfd7b6953f4ae6613d212163bd0cc863bffbe360c01e8933bfe5dd9c400076acbe5ff1343e320f123ee9a4c93f3429a23e03c329c0860c8cbe2dfa1e3da895143ee77c83c01a55efbfb1a188bf5caf14bd0b83d63deefc1cbd759f6cbf50aae8c06f796bbd02581d407937afbe84fabfc01344e34056faf340bdedf63ff853a7bff7061bbfeab7b3be4186b0c0acaabcbe1b26d0bebea4d2bf050553bfa03223c07f45043fd214be3f09aee3bed45fb73f2349213f269caebd4d053a3f48e602400755ddc0ba0ebcbdd1ce833dfcb970bd2bcdde3f8e80b1c0950e8940f00e41c08f55a03fa245213e9908b0bf24593d3e33d294c0f6f1b83ddd40413f984cacbd17678b3f8a5955be617b6b3e4cdd05be3b78d33d5e90d63f25bc07bd403fe7409fa9a0be72eab3c029479d3f74e646bf43dfaebfc6fb4fbe6da0a540"),
    (0x1dff0, 10, 0x3, "f0df0100000000004000000000000000000000000000000000000000bf1f0000030000003f50568600000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000fe8501c045f5b3bee0e5083fbfdfd9c0126a4c3f498255bd14a7503e63670d4066a579be8dfdf83d8801df3f4737a6bdfa0bd5bd112b70be3ce9f23d6bb38e3ffe8501c045f5b3bee0e5083fbfdfd9c0126a4c3f498255bd14a7503e63670d40a314df25ec850fd78801df3f4737a6bdfa0bd5bd112b70be3ce9f23d6bb38e3f9e1194bf65cc663f809274bddf63b93db2dfeabd693b5fbfb4cd31bf831d80bd06a5fdbfadb8a63d2842e03d673f963f9a35623f3108d1bddce398be8b2d78406ea5c1bff52d6c3dd0e6a9bdef8bd64082486cbdf96d84be04bfcabe933e3a40d6b2ad3f3d4ce83e782090407769e8406ab8e03ec18c2c3f2cff9fbd9b7006bf3e6dc3c08533f0be208fa5bffff77d4052250bbd8984603e5444053da3e320bea674b8bfcd03fd3dc8d2504087570dbd3a2f2b3e51751b3e7c2efb3fabb7513e0e69f63d15ddab40708bcc3d0fa8503e2276f4bf197fbc3ea45d96bdb30c65bd76ea1abd5ddfbd3e1859a7bf970946400a9a0e3fe1c1863fcc717fbfbb02ab3ede98773fa52a983dc0db43bf1f9cafbef23a95bfa95da1bff40a7340c3b977bd4614123eedde43bf68b3583ea77f93c0daf897be717297c01cc9c1bfcb5123beaefc23c0351ceec01080f03e2fd43b3fc2731a3e392058c0444cd03dd3ea094016f29a3e7d02e8beb8e16940b7b936beaa4b14bd0187b6bf6c3497c0dba40b3f"),
    (0x1dff0, 15, 0x5, "f0df0100000000004000000000000000000000000000000000000000801f000005000000d846acfe00000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000f33ab8beb6c381409d67464058c41fbdd7fb5e3e4a67183e21ae8dc00cf13abffbf823bd1e9af93ee5ba71bd00af893e5fd6264032b0983ee9d145c03472dec0f33ab8beb6c381409d67464058c41fbdd7fb5e3e4a67183e21ae8dc00cf13abffbf823bd1e9af93ee5ba71bd00af893e68942b4d32b0983ef40587653472dec013394abd566bcc3fbdaafa3ff8ec25c0f7cbfe3eeab8423e419359c0ac5380bd1bbb1540be3539bd05624ebea0ebf4c07faa603fd235ad40095bae3fd428f0be237e19bf264de7bd4d0221c048bf8bbe075a46bdba4f0f3ed11b24bdfca2c2402ba25d3e8e5100bd95abcfbef007e53f8ffa29bda2a65c4099f5d93f24624c3f33476e3df6e261bfdd7d5bc09865cf3f17ac49408ada7cc06108d3bf4c0676c03b8d5bbe5ea11d40259969be4078edbd9f8ea73d728b4b3e2974f63d742f3c3d4394393fc62cf9bf6d1d433ee8dfb53f27c289be5a59983ef1580fbd9c7d2f3d4b7ca03f2e256e3eb52a55bd903cf3beaf66fa3f42e4a640b9d6cc3dc49074be5365acc0962aaa3ffde0b0be382e44c0379c473e2accae3e810dc23dec0844c05b6f7d3dfedc8e3f45608b40e0549b40bf82034012b1db3e491de63d14866abd63bab7bd66dc313e8dc8bdbe88503fbe473a843dfa32cdbd112614bd3ca8483e6b6683bdcec8dc3ed53945bf30c14a40cfe2e33ee2f1963ed9470b3d640fd340"),
    (0x1dff0, 20, 0x0, "f0df0100000000004000000000000000000000000000000000000000809f0000000000005c578db700000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000dc4c58408b8286406ef6d9c0f54a6e3fd05f533defb027bf8229493ef9da61c0044877c0933313c0d623d0be3d09aebf78b9683f772e5e3e6ab9d93dc199b7c0dc4c58408b8286406ef6d9c0f54a6e3fd05f533defb027bf8229493ef9da61c0044877c0933313c0d623d0be3d09aebf78b9683f772e5e3e6ab9d93dc199b7c07c17c7c0ab8c023d0e3acfbf157af4bf70840ac00f4dacbd22d7593d196c88bfa466df3fb381b0bd76db0d3d5d1c9ac01872a4be974e96bf0a1ba03fe14ed0bfcc9ae93ebb17653edea9483fa5077c40c01464be1f81883df2dbd63da98a1c3ff453a2bec36ef43e4645853fed5ba3be680c0040a704893fdab90d3d713ff8bd1c32dabdcba636beae4dfd403539bdc010f9823f2ff9e1bfc254c840398d523e44d5f53dd3df074016639ebd7dbf1a3eb87acbbeb77e2140aa4c7ebf0194febf6cdded3fdb3948bd7e250abfc50eb1bf60318c3f3fb519bf92419b3ec973333d94eacebfe3d4db3de63496bf0d47193d08bd4bc0c7bce0c07ad3febf914c8c3ebc9c39bfebd02abf4e31ccc0558890c0b0bde4bf4fb5503f62a2fcbd593e083fe49362bdf34da1bdb6bae93e9df277bf58d385bdd7be87c04a4edc4021690abd0c70923ffb6b2f401e71e03ee5a5d4c0009eb1c05ff9e7be3277593de9ec593e34d1253e034bc9c086f455bd2dc2cf40a8bdbe40e78417401abda3bfb1e921bf"),
    (0x1dff0, 25, 0x0, "f0df0100000000004000000000000000000000000000000000000000bf1f00000000000093c6abd800000000ffff000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000006fc38d3f021a57407911ea3f00000000132e15be56dcb8c000000000f885583ff79086400000000041a046beacfc373f00000000bec6333d05bfcdc0a0a47a3f6fc38d3f021a57407911ea3f00000080132e15be56dcb8c000000080f885583ff79086400000008041a046beacfc373f00000080bec6333d05bfcdc0a0a47a3f8f9f5740a207ec3f99e247bf246bcfc033bcab3ff6d39ebfddba79bd987ea6bd17f12bc08a5b78bd6195fe404c2fdabe3ba2c7be5eb2f8c025764f4040b1a73d9f73d23e722c37bf29a113c0747825be434928bdc65db6be6d9ae4c0e838b7bf274791405a1af8bef125d2bf9ce6c13d4bd1e5be2e7651bdb54726c090b51f3faf8bf2c042c57e3fb943e9bec41954c0535a9cbe969bf7bdfd9da53d38c7ff3f376144bd2acd82bf811a6cbfecb194405b04ecc0fe6d8a3e45bd17bde00d4ac0bfe798bd12d22f3d49ca5140144f50bf63eff8be668d9f3d8dc555be8829453d473fc63efa7325be1173f5c03c9167bf6b3b6bbdce9980bdd5d6dc3e30ba8b40cf87663ee252f740d934163d64184f407308efbe36332b3d1d11ce3fd85f0cbd57e1d740ca0eadbda12fd7bd8c848f3d7b76b4bd9ef9d0bf6594ee3f80ba09bddf6bbcbeb24742bd6983bf40b47545c083a5ef3d068d573fad80a73e286a9a3e6747fa409a9da6c031503a3ddc8b21bd8bb5583f6e8dd840f5f5053ed00e29be"),
    (0x1dff0, 30, 0x4, "f0df0100000000004000000000000000000000000000000000000000801f000004000000d163c15200000000ffff000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000003ab1f940510f64bd7c00873fab61173f0e0b3c3f151741bf707dfc3e0ff22bbe223813c0195998bf3412c07fb3f6df3f76cc14405d597abf188b553d97938abe3ab1f940510f64bd7c00873fab61173f0e0b3c3f151741bf707dfc3e0ff22bbe223813c0195998bf3412c07fb3f6df3f76cc14405d597abf188b553d97938abeda7ad740710c1dbf1c9b663ecbfbad3eae9e6a40355610bd1072c93d2f1e2c3fc235ca3d39fa1040445e8fbfd3d4693e16d4b5c07d7c513eb81361bdb743303eaa4dbcc001a18ac06c86b8bfdbce68407eb68fbfc56bbfbd60ea54403f1a81c092621940c920c14094b3eec0e3090f3de6e54dbd0d44f3be08962bbec7c1b43f7a14c13d9199cf3dbc85d2beeba544c04e027abe5525aabeb0b6bf3f4f5aa53d62038740592bb5c0e49c983ef3c2f53eb6abd13f9d2f45bd58ecbf3fd703f13e4acfb24021f654c00c9909bdfb8012bd1e82c6bee582493e00d72ebf5fdef93d3218003fe9197640341a823f03008fbe86257e402d3fe0bfa816e3bfe709e6be1a7e1e40b1b6c33d5cc072400b6063bdee35523e75845640504b87bf6fa69f4002a131c079ec4cbf842b60be13c10bbf5653d0bdbd721d3ef8141abdf7d35440ea20514041db043dacfbe2be1b4388bebe1d3abf052a4a3ea013ee407fb2f73dd29d883f09a342bfd4d0a7be2306dd40263505404dca154048e729be07623ebd"),
    (0x1dff0, 35, 0x1, "f0df0100000000004000000000000000000000000000000000000000819f000001000000b309c68d00000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000247446bf33314d3ff6c4efbeddf71b3f1101807f173632408adc47c06122ee404c58323d3bb717bf5ec3e73d255339be40ea95bf9f5821bd72cdf63f29cef4bd247446bf33314d3ff6c4efbeddf71b3f1101807f173632408adc47c06122ee404c58323d3bb717bf5ec3e73d255339be40ea95bf9f5821bd72cdf63f29cef4bdc4a227c0534f70bf960c59bffd5a9ebd3860efbf3726e5402aceaabf8127dac0ec5ad9bd5b99be40fefe19bf451a283fe0c6acbfbf4cd23d12f357c04977813f1418aabd63249ebe663ea1bf8dc2f1bf88027f3f4744acc0fab451c011c09a3d3c7a7abf6b10b7bdce6ab83fd573f84030b3803ecf2c8dbde2b32b3ed921e53e64213f3e737db53e36245d3f1d4edd3dd87820bf5726d3c0ca8fed3ea1bc83be8cad003f7b8b49c09e0ac13d657165bd80f3a040df50203db2e812bf69b0fd3eb4be5bbd835a274006bec940adfdf93d28c3984067ccda3f9a5e8b3f311dbebddcf400c08b0a87bf6ede10bef51228bdd08772c0efb8acbf8291bac0f92214c004f0b43e93bb243fd60b643f3dd120bd78e16cc0773684bf6a21783fc1e1b23f2c5050bd9b8d40bf3ee644c08558393f20709abdff6493bf52ae8f3f8979313e54b5bf3fa3a01ec0a60d69c0cdc86a3dc8d3e1bd8764d03f3ad8c0bd510a0b3d7cbf83beab14873e0e22ba3d1542d2bd70acfdc00f55f5bf223f3f3d19b49e3f"),
    (0x1dff0, 55, 0x1, "f0df0100040000004800000000000000000000000000000000000000801f0000010000005fcb229700000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000652bdfbf80656b3edf1ad440b22a30bf690ac6bfb450e4be83c4423d0620ea3dadf72abd2875b13f67d6873f9ae0d0be31b711c0dcc61b3f8bb48fbf6e80bdbdf54c78c0d079a13d80656b3edf1ad440b22a30bf690ac6bfb450e4be83c4423d0620ea3dadf72abd2875b13f67d6873f9ae0d0be31b711c0ddfebea18bb48fbf6e80bdbdf54c78c0ff2e9c3f52f07d4089d396bf5447c1c0a30a5f3fa66fea3fcdc2083ec885833d876ef2bd3a5a773e51a41b3e7c91b740abbed43e0ec4673e157cafbd709ed53f0f9fd840220146be198e423ea420df3fb3f3c8bd76a537be5d5e353f18ccd2bf97e0ccbe0a851140e1b04e3fcc9460bfbbc98b40deb3ab3fa5897fbdc0ae5d3f1f53113df28575bea92c67bff48df83fc360f1c0468f49bfed1d97c068e6acbda716acc0daa381c07121973f1cac773dcbd8d140aed74abe353b293f10134bbd2f4b67c0c27eb94039afcdbe448f42c0d35109bd162d9d407d010740b8d4963db710d1bdaab614bf01f65dbd6cd7d13fdbebf7bf7e2fe2bec590a5bd60cb42c03f87bbc092ebfe40c9157f3d9424323fe3c601c0e67e6fbe0d099e3f0897553dc7cebc3d7abd573d912ecc40bc1604beeb020f3d4ebbcebd558a2d40b0d729be4f07af3e62ccf2bd5960443ee44d7c3df3bf8b3eb684bd409d34b5bd582d6e3dd75030bf4ab817bd21cb4a3d0c6ae33efb1de8401e7b2d3f"),
    (0x1e5d0, 0, 0x0, "d0e50100000000000000000023000000450000002c01000000000000801f0000000000006f4f9d2100000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000ef7e686f829fa7ecf9d8319e042ebb5193e1a975d6f94aed3de7ae8e78ff67c077bc38646aef0656c15787bf2c4e1e759b736ae43e94098a852e0a8a204e79d8ffaad830523c78be89af94b454734dcaa34685a1a67b4370cd5e56e6c8719c9a876a3e883a263b6d510055157c3dc937ab7a42410e5062041598b072700a0c460f1b249c224d8331196a2799a44c2614b32fee0076b103d85dfad90118b856a197dc87f50a51f860e10c4f03cc408d28bb8558e7de3f7950a5a5b7dec01adfe41fcf2b5df2d135a6a908739ff4b93a03c39c55f5469b481dedb9d2d068d25bf5a71216d4da6f4b9f717d1e4e1c58ff99cb943d66ae63ab7e3557d8b0107f57ee2fc7109cc2ca3c4c398b402144bbbf3cd38d6c0016390f5c7d9d198db8c0b0fcb70c2a50aa82814d0152ac886c83f4d7dba7c2757ebb952ac5ac0b5e60371a893f03340d923785f2c9f1980e94502a87e30224d4e68a94a30da5c74a08839ab2c7ca44aa7a892718918a21a4bcc28177ebbef8054e47154b55a68a7db0430c194f83360162183cd7593cc57de4792f1af3fbac62b69055c69dd0358858199ef7d74c27474a840a032127e77f0c16fca6fbd9304f1e074702e543ce5800a4528f5f47f974326dce77e96a4e3b3437c4ee037978ee864a0f2a2d20fdbda88380e1e792d2bf1a733739b127a6795c7df87d0bf9fbe1eefa876d75858f7b505852ba"),
    (0x1e5d0, 17, 0x24, "d0e50100000000000000000023000000450000002c01000005000000bf1f000024000000ca5f7275171e000032220000000000000047549cfabffa84e260115055653cca00000000006b20a0fabfce3a6e95d503947c30030000000000cf3cff01c0e283d6ced9b1f11664710000000000738dc001c036f44cab1ddeea71d8c80870ed0fc7d3e8967afe1159917ba7c7bcff542cebd700544e8c74ec5527df61b0d0bcf54fac5b53622d75d2594d090be4566a0ef334b8d2b6759d809d711a00584660dfd795f1ce4a3966a22158adce0c939267fb32a3411e8c8b92e50447f600715a845fb00c07995ff66124bbda9b34542aa703f235d0866fe4ef2d018e53a8f0812ce71b53c51a685418b198bc445c3a22c80b9268bceebf01bb75863c2c506581ba6ff82e2802cba440790ee20084e57ec313333723561d7101bdb4433ef86e5706f7654e3bea8a2971413dbe19acf5d8521bf521e1be27742205acb825a0add6877f8423a0d2476e7509452827d40add0223f8ac82267f80054d8c542148c1255107746446baa1722ad145dbdbfcc4cb952b5ce0448ec3bf209575f466f0493f598f548b34a2382aad995ff66124c4f9b53341c825f6948f4fdd87190898e77116174656608aacfc5861b27c474ca84ff83bc7f4045e93017925e36866403ae0689f684797729d4596295ed5fa7411ca2e430efad3c65e5b066da72b38e8e100d527dc24775aabd478f1824bd79c9ff90a4b36f0d62e979629b5f4ce1c907e1e0eafc0787642766d2eb9408ec1c4f28210535ff3f496dce0f3fdea63c138b0d7d0373611fd2a9e473d81b73054ecaa9ed75ba9a318fece1b3c45aa1f95e0169f0dbf5c808c12c38e9249072a9c1468999f6334a5a0660e5d558d52db0d"),
    (0x1e5d0, 50, 0x0, "d0e50100000000000000000023000000450000002d01000010000000809f000000000000cd1a878a26070000022000006d9ecc49a9b16614ffff00000000006a5bf1ff3fc1d3f6422c9a2fa99b4f00000000003ec0c4fabf856a1331205ad9ddff4600000000005228b0014089abf301543f882ca3a20000000000d6a5d001c013a5824e56e7b165bdf609e0f8c8b4adf7f7e7b6eaf4212a419f97d2acefeee41ba7db77be31ce28052e4752a047df447f56efb0d2f1730709e72d6dd444b2a123ea9c3226c91b314d4eb371489b41190786aad2ba8b2df7d1279594fc3e48192b8ece748e4dc459b0a17ebf2efe5c126d9ecc49a9b166149981ec23247e05f333b37c15f65e2583ddc9300f9841ec2817d868da8a161a346114377a4ca2d2603b7937ed5e9d5039256568a240d4a5f49f3aac757247108f2900dcf6744bac7143009306c6a88b2a6d691b86e8bb794327ee23845a95f484f16426069c1923b44b68a7de2e21d06db5f6b6fa9098b2f5af125ac542a08af8b962c5bdc4acdb2853d190b596a64b99fd2c4c6e380aef9437c81c0a2a080ac581194c09eca40e855b5befeefed8dfa8452c1031e0b0a17ebf2efe5c126d9ecc49a9b16614a208c5632667826658a2b48d14dcb9882c915e4766d43afa6ee7d61132d1323c44aa0e6b52207ccec45c77d505ad7a301d58f9cf8e39dbe2ad783fd9d3e985642be8e373ff468d36be0ca51d202445d822e54657c80b89cac95974a1ae1ea08cf74aa57b4d8bac9ee463116583063f80ddfadcdf32ed0ab262864469e2f6e5b4486f64835ca1c606d847a6ad4fbd6628edafa967eec31b9a186efe318fdd6cdcbe85068b4cc17e6e38522af5a4d5a7d0f1eefdef1a3af3828b745ef9d4a11704fad2b6"),
    (0x1e5d0, 66, 0x8c, "d0e50100000000000000000024000000450000002e01000002000000bf1f00008c000000112305e500000000ffff00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000914e1150bcb6c6deeb22b1914e5b4a9f55aa34deb07746234f27e3ca626c58e25980ad8be4ed12fef3df71e9b6242d559d54202258cd1e1dd770680a4a58b16521ebd7ae0c0a4e1bfb3d92b21e1b11a0e54709d400d8e9b85feb5ee432c14fa3e9ae572c34ab5481035e8c4286de1b352da498c4a837fe11e7b6ecdf1a47e3c8b1ebd7ef5c7197760b5d46abee0e270e75899bf9508c864e6ff3fb88028a0f5a79c1677a84fc9aaf135ece90564c4000bd178352f87501faf7c0ba08ea29ecee4150fa8eacec77111b809e04be362922056fe4bca094c1af7f3f1bced2c684c209b8e66ed4e15ac423e3ba78266ed7024daff8f848886d15078f5346ba005911d11868a6fc7b04962ba7abbf8e92f4af95f81ceef0f07f258fcf5da5a277dc4799921d69245b49ac33ecfc1cf6435e8cdd6a528f986ec7c9172178be8acbf60061458a7e4c1f92873bd2be655e22a6f62526be4f40a1e6c59fa3a4ec729c83d4295195be74685b5543790531c6cd91bf6d4a2927e828d4f12777290b5a8ad2f5f1d5091e9cd6b5924b0169182ee69a70b5f7802690a55ac4afbb107e423527a2b9f3164bc409c6fe538a8508960b6f62fd4d569c38b7982d3791a84a2a3d395f81cacfd9eca144dd5b347ba1fedd6fa3456d5ec9e0fd80c1bf1703401242b409497aab00143ffe88631f6ea766fd32ae8d75f22488195a32476f762ffae3b7b3"),
    (0x1e5d0, 122, 0x22, "d0e50100000000000000000024000000450000002c01000014000000bf1f000022000000b5de2f2d2e0100000a200000f71a5a502ab1e2f3ffff254d8741409ca7019f620000000000724f9dfbbf2968b5a2749326f343a80000000000c630a500406d511731e883b4f8271600000000003412c0ff7ff1cc2cd59c61e6ec4b10bb3821f8de56fc9ca5d0893bc049ad8b1f325e93f2d83625a9634a2af4586cc1c3af34ea46922e49ed44eaca68e1ef9ca7d594cbda566dbd7138e1e61cd76435cb07ff21ae3a50563542e150106e6d8f2fea67dec2919bcd39a65ae5441ad53bd3605cbf16f04e377da892b35fe75564f71a5a502ab1e2f3325cfc6c22c2b590dbdaacfd7e52cc5cc557fb6960e667553fe6df7792beb104c9cca5e7946f130fe39554a4e6019eeb0db0ac5708129eafc70d6de57af0e4ae91c5c9d1bcc18e93ebb13b874e9e4d435511110ab0b2813d4f26677c625fa66459d774f3e458dc2ef34e4e17b6c798549d9b89e85868c111d74f6c634aabbd3c21228a9e0cd544a8fb8cfc021e1ef1c7e56e9b6600d3df345faadeb43274e6c6e9c5508134d62450038cbae68641fcf32dab6f88a892b35fe75564f71a5a502ab1e2f3325cfc6c220b6c800deed113a4757053f75047e7056f7267a602fd1e147998025084e72139134d4a41566fc5aebdde37a6f89079b0f71f96caeafce9754107f026ac37dc8e1b4f98abbeb9525c05163206a00f3da87f7e62a2d2f93c14094f93f4d48c48112392eec52651319d4d36fbca486358f007ae825aba9317e5d18fa7b0fc86a7032b36555a8ed58a10955f703ff02bc6908fce70d6a26a6d3e99e94b6a24c64db1335bd893f6e6bcdaddb1122a9809d5301700eb888a1ea6d4617c83344cea2370"),
    (0x1e5d0, 483, 0xa4, "d0e50100000000000000000028000000410000006500000014000000bf1f0000a4000000f8f3acfa0000000056550000226518cfa45e3961ffff000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000007831aabd774681826af1b140c17102ff2ca0ba449b9d06ba3eb6b3b585e839dd20c00140ff7432f2527e8310890973cd5405746fa3b0a6a4a6dd3143cd587d29c82333f58774d18e3aa8ae52519afe737c0fc2a3ab2491620ef21ca715d2b6e470fc78350f6518cf226518cf226518cf226518cfa45e3961a45e3961a474a7be18ea6100976605210a535415e126c706cc9202babbaff90ade616470a55f347fc08c50e71f995ad2f21312f8a962eefbf44b5aa5c3061c0746fd976cedb3e60a6884fb47a71c1e09daf1af7e711705641c2a11a2cb3ed16aae05e72935916bf71071edd62f111accc28c31aa3965fa5d44cd0ba9d3777591161bbf207d1714b0b8f2047ab7965c1baa840e3c016ca1066cd5c26fdbd1e8617edd4177c566552a60a9f4723fcdb7189279b2c4c94b313594e2c2fae36c0fbfe6ecc4b70d9f482a0835c3d9c7d441407a0bfd819124c5c7bc942c80eb6851084ee9515755e02a17b0354b674fcdd4b062dac10d5916dc7fe48b349af3e51aaab672260c9d4add5f584bbb8fd7d68e844a8648dc2141d96e0c68a3c9fb035cbe1e2934f4e5fd646f001616ed5f11523932afcc8ae9c483f234c9554803e308bd86aca08b2d1a6b31a835b2f9e79c44291af5fdfdb1c186415c4fbc2b0ba3993cee9c457375bfbc26504aba1a6f99501302f87f507957f187849a5bd713648ac2569a3007bd0dcb09"),
];

#[test]
fn fast_matches_captured_vectors() {
    for &(method, index, eax, expected) in CAPTURED {
        let mut packet = vectors(method)[index].clone();
        assert_eq!(
            run(&mut packet),
            eax,
            "RVA {method:#x}, vector {index}, EAX"
        );
        assert_eq!(hex(&packet), expected, "RVA {method:#x}, vector {index}");
    }
}

#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn fast_matches_original() {
    for method in METHODS {
        let inputs = vectors(method);
        for batch in inputs.chunks(100) {
            compare_abi("Ngi32.dll", method, CELL, "ngifast", batch, run);
        }
    }
}

fn quaternion_word() -> impl proptest::strategy::Strategy<Value = u32> {
    use proptest::prelude::*;
    prop_oneof![
        3 => any::<u32>(),
        4 => proptest::sample::select(SPECIAL.to_vec()),
        3 => (any::<u32>(), 0x7a_u32..=0x82).prop_map(|(bits, exponent)|
            (bits & 0x807f_ffff) | (exponent << 23)),
        2 => 0_u32..=0x3f80_0000,
    ]
}

#[test]
fn fsincos_keeps_the_input_when_c2_is_set() {
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x5f00_0000); // 2^63
    let input = stack.st[0];
    stack.fsincos();
    assert_eq!(stack.status & 0x3c00, 0x3c00);
    assert_eq!(stack.tags, 0x3fff);
    assert_eq!(stack.st[0], input);
    assert_eq!(stack.fstp_m32(), 0x5f00_0000);

    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0);
    stack.fsincos();
    assert_eq!(stack.fstp_m32(), 0x3f80_0000);
    assert_eq!(stack.fstp_m32(), 0);
    assert_eq!(stack.tags, 0xffff);
}

#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn quaternion_15d80_generated_matches_original() {
    use crate::property;
    use proptest::prelude::*;

    // All spans remain in the 512-byte buffer while shrinking. Include byte
    // offsets and partial overlap in both directions.
    let layout = prop_oneof![
        4 => (0_u32..=496, 0_u32..=496, 0_u32..=496),
        3 => (15_u32..=481, -15_i32..=15, 0_u32..=496)
            .prop_map(|(first, delta, out)| (first, (first as i32 + delta) as u32, out)),
        3 => (0_u32..=240, 256_u32..=496, 0_u32..=496),
    ];
    let t = prop_oneof![
        4 => quaternion_word(),
        4 => proptest::sample::select(vec![
            0, 0x8000_0000, 0x3f00_0000, 0x3f80_0000, 0xbf80_0000,
            0x4000_0000, 0x5ea2_f982, 0x5ea2_f983, 0x5ea2_f984,
            0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0x7f81_2345,
        ]),
    ];
    property::compare(
        "Ngi32.dll RVA 0x15d80",
        property::seed(0x15d80),
        1024,
        (
            layout,
            proptest::array::uniform4(quaternion_word()),
            proptest::array::uniform4(quaternion_word()),
            t,
            any::<u32>(),
            0_usize..3,
            0_usize..3,
            0_u8..6,
        ),
        |((mut first, mut second, out), mut a, mut b, t, seed, occupied, csr, mode)| {
            // Keep independent, controlled dot products around both sides of
            // the arc threshold alongside unrestricted overlapping inputs.
            if mode < 4 {
                first = 16 + (seed & 3);
                second = 64 + (seed & 3);
                a = [0, 0, 0, 0x3f80_0000];
                let d = [0x3f7f_ff57, 0x3f7f_ff58, 0x3f7f_ff59, 0x3f00_0000][mode as usize];
                b = [0, 0, 0, d | (seed & 0x8000_0000)];
            }
            let mut rng = Lcg(seed);
            let mut buffer = fill(&mut rng, 4);
            put_words(&mut buffer[first as usize..], &a);
            put_words(&mut buffer[second as usize..], &b);
            let x87 = x87_state(&mut rng, occupied);
            packet(
                SLERP,
                call(first, second, [out, t, 0, 0]),
                MXCSRS[csr],
                rng.next(),
                &x87,
                &buffer,
            )
        },
        |inputs| oracle::original_results("Ngi32.dll", SLERP, CELL, "ngifast", inputs),
        run,
    );
}

#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn point_transforms_generated_match_original() {
    use crate::property;
    use proptest::prelude::*;

    // The two operands may be unaligned and overlap in either direction.
    // Bounds remain valid while shrinking each generated layout.
    let layout = prop_oneof![
        4 => (0_u32..=464, 0_u32..=500),
        4 => (12_u32..=452, -11_i32..=47)
            .prop_map(|(matrix, delta)| (matrix, (matrix as i32 + delta) as u32)),
        2 => proptest::sample::select(vec![
            (0, 0), (0, 1), (4, 0), (16, 21), (48, 79), (0, 36),
            (452, 499), (464, 500),
        ]),
    ];
    for method in [TRANSFORM_POINT, TRANSFORM_DIRECTION] {
        property::compare(
            &format!("Ngi32.dll RVA {method:#x}"),
            property::seed(u64::from(method)),
            1024,
            (
                layout.clone(),
                any::<u32>(),
                0_usize..=7,
                0_u32..=4,
                0_usize..3,
            ),
            |((matrix, vector), seed, occupied, pattern, mode)| {
                let mut rng = Lcg(seed);
                let mut buffer = fill(&mut rng, pattern);
                let matrix_words: [u32; 12] = std::array::from_fn(|_| rng.word(pattern));
                let vector_words: [u32; 3] = std::array::from_fn(|_| rng.word(pattern));
                put_words(&mut buffer[matrix as usize..], &matrix_words);
                put_words(&mut buffer[vector as usize..], &vector_words);
                let stack = x87_state(&mut rng, occupied);
                packet(
                    method,
                    call(matrix, vector, [0; 4]),
                    MXCSRS[mode],
                    rng.next(),
                    &stack,
                    &buffer,
                )
            },
            |inputs| oracle::original_results("Ngi32.dll", method, CELL, "ngifast", inputs),
            run,
        );
    }
}

#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn quaternion_17d70_generated_matches_original() {
    use crate::property;
    use proptest::prelude::*;

    let layout = prop_oneof![
        (0_u32..=112, 0_u32..=124).prop_map(|(dst, q)| (dst * 4, q * 4)),
        (3_u32..=109, -3_i32..=15)
            .prop_map(|(dst, delta)| (dst * 4, (dst as i32 + delta) as u32 * 4)),
    ];
    property::compare(
        "Ngi32.dll RVA 0x17d70",
        property::seed(0x17d70),
        1024,
        (
            layout,
            proptest::array::uniform4(quaternion_word()),
            any::<u32>(),
            0_usize..=4,
            0_u32..=2,
        ),
        |((dst, q), words, seed, occupied, pattern)| {
            let mut rng = Lcg(seed);
            let mut buffer = fill(&mut rng, pattern);
            put_words(&mut buffer[q as usize..], &words);
            let x87 = x87_state(&mut rng, occupied);
            packet(
                QUATERNION_X87,
                call(q, dst, [0; 4]),
                0x1f80,
                rng.next(),
                &x87,
                &buffer,
            )
        },
        |inputs| oracle::original_results("Ngi32.dll", QUATERNION_X87, CELL, "ngifast", inputs),
        run,
    );
}

mod quaternion_17d70_vectors {
    use super::*;
    struct Case {
        name: &'static str,
        q_index: usize,
        q: [u32; 4],
        matrix: [u32; 16],
        status: u16,
    }

    // Ngi32.dll 0x17d70, captured in quat.log with CW=0x007f and one live
    // lower x87 register. The alias case places the quaternion inside the output.
    const CASES: &[Case] = &[
        Case {
            name: "identity",
            q_index: 24,
            q: [0x3f800000, 0x00000000, 0x00000000, 0x00000000],
            matrix: [
                0x3f800000, 0x00000000, 0x80000000, 0x00000000, 0x00000000, 0x3f800000, 0x00000000,
                0x00000000, 0x00000000, 0x80000000, 0x3f800000, 0x00000000, 0x00000000, 0x00000000,
                0x00000000, 0x3f800000,
            ],
            status: 0x3800,
        },
        Case {
            name: "mixed",
            q_index: 24,
            q: [0x3f000000, 0x3e800000, 0xbf400000, 0x3f200000],
            matrix: [
                0xbf680000, 0xbf800000, 0x3ee00000, 0x00000000, 0x3e800000, 0x3dc00000, 0x3f980000,
                0x00000000, 0xbf880000, 0x3f300000, 0xbe800000, 0x00000000, 0x00000000, 0x00000000,
                0x00000000, 0x3f800000,
            ],
            status: 0x3800,
        },
        Case {
            name: "sign_zero",
            q_index: 24,
            q: [0x80000000, 0x00000000, 0x80000000, 0x00000000],
            matrix: [
                0x3f800000, 0x00000000, 0x80000000, 0x00000000, 0x80000000, 0x3f800000, 0x00000000,
                0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x00000000, 0x00000000, 0x00000000,
                0x00000000, 0x3f800000,
            ],
            status: 0x3800,
        },
        Case {
            name: "denormal",
            q_index: 24,
            q: [0x00000001, 0x80000001, 0x007fffff, 0x807fffff],
            matrix: [
                0x3f800000, 0x00000000, 0x80000000, 0x00000000, 0x80000000, 0x3f800000, 0x00000000,
                0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x00000000, 0x00000000, 0x00000000,
                0x00000000, 0x3f800000,
            ],
            status: 0x3832,
        },
        Case {
            name: "overflow",
            q_index: 24,
            q: [0x7f7fffff, 0xff7fffff, 0x4f800000, 0xcf800000],
            matrix: [
                0xe0800000, 0x00000000, 0xff800000, 0x00000000, 0xff800000, 0xff800000, 0xff800000,
                0x00000000, 0xffc00000, 0x7f800000, 0xff800000, 0x00000000, 0x00000000, 0x00000000,
                0x00000000, 0x3f800000,
            ],
            status: 0x3a29,
        },
        Case {
            name: "qnan",
            q_index: 24,
            q: [0x7fc12345, 0xffc54321, 0x3f800000, 0x00000000],
            matrix: [
                0xbf800000, 0xffc54321, 0x7fc54321, 0x00000000, 0xffc54321, 0xffc54321, 0xffc54321,
                0x00000000, 0xffc54321, 0xffc54321, 0xffc54321, 0x00000000, 0x00000000, 0x00000000,
                0x00000000, 0x3f800000,
            ],
            status: 0x3800,
        },
        Case {
            name: "snan",
            q_index: 24,
            q: [0x7fa12345, 0xffa54321, 0x3f000000, 0x80000000],
            matrix: [
                0x3f000000, 0xffe54321, 0x7fe54321, 0x00000000, 0xffe54321, 0xffe54321, 0x7fe12345,
                0x00000000, 0xffe54321, 0x7fe12345, 0xffe54321, 0x00000000, 0x00000000, 0x00000000,
                0x00000000, 0x3f800000,
            ],
            status: 0x3801,
        },
        Case {
            name: "infinity",
            q_index: 24,
            q: [0x7f800000, 0xff800000, 0x00000000, 0x3f800000],
            matrix: [
                0xbf800000, 0xffc00000, 0xffc00000, 0x00000000, 0xffc00000, 0xff800000, 0xff800000,
                0x00000000, 0xffc00000, 0x7f800000, 0xff800000, 0x00000000, 0x00000000, 0x00000000,
                0x00000000, 0x3f800000,
            ],
            status: 0x3801,
        },
        Case {
            name: "alias",
            q_index: 5,
            q: [0x3f000000, 0x3e800000, 0xbf400000, 0x3f200000],
            matrix: [
                0x3e600000, 0xbf200000, 0xbea00000, 0x00000000, 0x3f200000, 0x3dc00000, 0x3e800000,
                0x00000000, 0xbea00000, 0xbe800000, 0x3f600000, 0x00000000, 0x00000000, 0x00000000,
                0x00000000, 0x3f800000,
            ],
            status: 0x3800,
        },
    ];

    #[test]
    fn native_vectors() {
        const LIVE: [u8; 10] = [0, 0, 0, 0, 0, 0, 0, 0xa0, 0xff, 0x3f];
        for case in CASES {
            let mut words: [u32; 128] = std::array::from_fn(|i| 0x5a00_0000 + i as u32);
            words[case.q_index..case.q_index + 4].copy_from_slice(&case.q);
            let mut expected = words;
            expected[4..20].copy_from_slice(&case.matrix);
            let memory: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
            let expected: Vec<u8> = expected.into_iter().flat_map(u32::to_le_bytes).collect();
            let mut stack = X87Stack::EMPTY;
            stack.status = 0x3800;
            stack.tags = 0x3fff;
            stack.st[0] = LIVE;
            let mut image = packet(
                QUATERNION_X87,
                call((case.q_index * 4) as u32, 16, [0; 4]),
                0x1f80,
                0x12345678,
                &stack,
                &memory,
            );
            assert_eq!(run(&mut image), 0, "{} EAX", case.name);
            assert_eq!(&image[BUFFER..], expected, "{} memory", case.name);
            assert_eq!(read_word(&image, CSR), 0x1f80, "{} MXCSR", case.name);
            assert_eq!(read_word(&image, 9), 0x12345678, "{} cell", case.name);
            assert_eq!(
                read_word(&image, 10),
                u32::from(case.status),
                "{} status",
                case.name
            );
            assert_eq!(read_word(&image, 11), 0x3fff, "{} tags", case.name);
            assert_eq!(&image[ST..ST + 10], &LIVE, "{} live ST(0)", case.name);
        }
    }
}

// Control vectors captured with Ngi32.dll RVA 0x15d80 through ngifast.
// Raw x87 register payloads include the empty slots, as returned by FNSAVE.
struct SlerpVector {
    name: &'static str,
    first: [u32; 4],
    second: [u32; 4],
    t: u32,
    occupied: bool,
    initial_mxcsr: u32,
    layout: [u32; 3],
    output: [u32; 4],
    mxcsr: u32,
    cell: u32,
    status: u16,
    tags: u16,
    registers: &'static [(usize, u64, u16)],
}

const SLERP_VECTORS: &[SlerpVector] = &[
    SlerpVector {
        name: "same",
        first: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        second: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        t: 0x3f000000,
        occupied: false,
        initial_mxcsr: 0x1f80,
        layout: [16, 64, 112],
        output: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        mxcsr: 0x1f80,
        cell: 0x41234567,
        status: 0x0100,
        tags: 0xffff,
        registers: &[
            (6, 0x8000000000000000, 0x3ffe),
            (7, 0x8000000000000000, 0x3ffe),
        ],
    },
    SlerpVector {
        name: "antipodal",
        first: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        second: [0x00000000, 0x00000000, 0x00000000, 0xbf800000],
        t: 0x3f000000,
        occupied: false,
        initial_mxcsr: 0x1f80,
        layout: [16, 64, 112],
        output: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        mxcsr: 0x1f80,
        cell: 0x41234567,
        status: 0x0100,
        tags: 0xffff,
        registers: &[
            (6, 0x8000000000000000, 0xbffe),
            (7, 0x8000000000000000, 0x3ffe),
        ],
    },
    SlerpVector {
        name: "arc-orthogonal-zero",
        first: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        second: [0x00000000, 0x00000000, 0x3f800000, 0x00000000],
        t: 0x00000000,
        occupied: false,
        initial_mxcsr: 0x1f80,
        layout: [16, 64, 112],
        output: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        mxcsr: 0x1f80,
        cell: 0x3f7ff800,
        status: 0x0020,
        tags: 0xffff,
        registers: &[
            (5, 0x8000000000000000, 0x3fff),
            (6, 0x0000000000000000, 0x0000),
            (7, 0x8000000000000000, 0x3fff),
        ],
    },
    SlerpVector {
        name: "arc-orthogonal-mid",
        first: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        second: [0x00000000, 0x00000000, 0x3f800000, 0x00000000],
        t: 0x3f000000,
        occupied: false,
        initial_mxcsr: 0x1f80,
        layout: [16, 64, 112],
        output: [0x00000000, 0x00000000, 0x3f34ff4b, 0x3f3504f3],
        mxcsr: 0x1f80,
        cell: 0x3f7ff800,
        status: 0x0020,
        tags: 0xffff,
        registers: &[
            (5, 0x8000000000000000, 0x3fff),
            (6, 0xb4ff4b0000000000, 0x3ffe),
            (7, 0xb504f30000000000, 0x3ffe),
        ],
    },
    SlerpVector {
        name: "arc-negative",
        first: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        second: [0x00000000, 0x00000000, 0x3f5db3d7, 0xbf000000],
        t: 0x3f000000,
        occupied: true,
        initial_mxcsr: 0x1f80,
        layout: [16, 64, 112],
        output: [0x00000000, 0x00000000, 0xbefff6f2, 0x3f5db3d7],
        mxcsr: 0x1fa0,
        cell: 0x3f93c800,
        status: 0x3020,
        tags: 0x1fff,
        registers: &[
            (5, 0x8000000000000000, 0x3ffe),
            (6, 0x93c8000000000000, 0xbffe),
            (7, 0x93cfd70000000000, 0x3ffe),
        ],
    },
    SlerpVector {
        name: "threshold-previous",
        first: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        second: [0x00000000, 0x00000000, 0x00000000, 0x3f7fff57],
        t: 0x3f000000,
        occupied: false,
        initial_mxcsr: 0x1f80,
        layout: [16, 64, 112],
        output: [0x00000000, 0x00000000, 0x00000000, 0x3f7fffd6],
        mxcsr: 0x1fa0,
        cell: 0x435ec800,
        status: 0x0020,
        tags: 0xffff,
        registers: &[
            (5, 0xa900000000000000, 0x3fee),
            (6, 0xfffc8a0000000000, 0x3ffd),
            (7, 0x8001e50000000000, 0x3ffe),
        ],
    },
    SlerpVector {
        name: "threshold",
        first: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        second: [0x00000000, 0x00000000, 0x00000000, 0x3f7fff58],
        t: 0x3f000000,
        occupied: false,
        initial_mxcsr: 0x1f80,
        layout: [16, 64, 112],
        output: [0x00000000, 0x00000000, 0x00000000, 0x3f7fffd6],
        mxcsr: 0x1fa0,
        cell: 0x435f7000,
        status: 0x0020,
        tags: 0xffff,
        registers: &[
            (5, 0xa800000000000000, 0x3fee),
            (6, 0xfffad50000000000, 0x3ffd),
            (7, 0x8002bf0000000000, 0x3ffe),
        ],
    },
    SlerpVector {
        name: "threshold-next",
        first: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        second: [0x00000000, 0x00000000, 0x00000000, 0x3f7fff59],
        t: 0x3f000000,
        occupied: false,
        initial_mxcsr: 0x1f80,
        layout: [16, 64, 112],
        output: [0x00000000, 0x00000000, 0x00000000, 0x3f7fffac],
        mxcsr: 0x1fa0,
        cell: 0x41234567,
        status: 0x0100,
        tags: 0xffff,
        registers: &[
            (6, 0x8000000000000000, 0x3ffe),
            (7, 0x8000000000000000, 0x3ffe),
        ],
    },
    SlerpVector {
        name: "c2-previous",
        first: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        second: [0x00000000, 0x00000000, 0x3f800000, 0x00000000],
        t: 0x5ea2f982,
        occupied: false,
        initial_mxcsr: 0x1f80,
        layout: [16, 64, 112],
        output: [0x80000000, 0x80000000, 0xbf69f6d3, 0xbecfafb5],
        mxcsr: 0x1f80,
        cell: 0x3f7ff800,
        status: 0x0020,
        tags: 0xffff,
        registers: &[
            (5, 0x8000000000000000, 0x3fff),
            (6, 0xe9f6d30000000000, 0xbffe),
            (7, 0xcfafb50000000000, 0xbffd),
        ],
    },
    SlerpVector {
        name: "c2-threshold",
        first: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        second: [0x00000000, 0x00000000, 0x3f800000, 0x00000000],
        t: 0x5ea2f983,
        occupied: false,
        initial_mxcsr: 0x1f80,
        layout: [16, 64, 112],
        output: [0xffc00000, 0xffc00000, 0xffc00000, 0xffc00000],
        mxcsr: 0x1f80,
        cell: 0x3f7ff800,
        status: 0x0c61,
        tags: 0xffff,
        registers: &[
            (0, 0x8000000000000002, 0x3fff),
            (1, 0x8000000000000003, 0x3fff),
            (2, 0x8000000000000004, 0x3fff),
            (3, 0x8000000000000005, 0x3fff),
            (4, 0x8000000000000000, 0x3fff),
            (5, 0x0000000000000000, 0x0000),
            (6, 0xc000000000000000, 0xffff),
            (7, 0xc000000000000000, 0xffff),
        ],
    },
    SlerpVector {
        name: "c2-next-occupied",
        first: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        second: [0x00000000, 0x00000000, 0x3f800000, 0x00000000],
        t: 0x5ea2f984,
        occupied: true,
        initial_mxcsr: 0x1f80,
        layout: [16, 64, 112],
        output: [0x00000000, 0x00000000, 0x00000000, 0x5f000001],
        mxcsr: 0x1f80,
        cell: 0x3f7ff800,
        status: 0x3c20,
        tags: 0x3fff,
        registers: &[
            (0, 0x8000000000000000, 0x3fff),
            (1, 0x8000000000000003, 0x3fff),
            (2, 0x8000000000000004, 0x3fff),
            (3, 0x8000000000000005, 0x3fff),
            (4, 0x8000000000000000, 0x3fff),
            (5, 0x0000000000000000, 0x0000),
            (6, 0x0000000000000000, 0x0000),
            (7, 0x8000010000000000, 0x403e),
        ],
    },
    SlerpVector {
        name: "t-qnan",
        first: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        second: [0x00000000, 0x00000000, 0x3f800000, 0x00000000],
        t: 0x7fc12345,
        occupied: false,
        initial_mxcsr: 0x1f80,
        layout: [16, 64, 112],
        output: [0x7fc12345, 0x7fc12345, 0x7fc12345, 0x7fc12345],
        mxcsr: 0x1f80,
        cell: 0x3f7ff800,
        status: 0x0020,
        tags: 0xffff,
        registers: &[
            (5, 0x8000000000000000, 0x3fff),
            (6, 0xc123450000000000, 0x7fff),
            (7, 0xc123450000000000, 0x7fff),
        ],
    },
    SlerpVector {
        name: "t-infinity",
        first: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        second: [0x00000000, 0x00000000, 0x3f800000, 0x00000000],
        t: 0x7f800000,
        occupied: false,
        initial_mxcsr: 0x1f80,
        layout: [16, 64, 112],
        output: [0xffc00000, 0xffc00000, 0xffc00000, 0xffc00000],
        mxcsr: 0x1f80,
        cell: 0x3f7ff800,
        status: 0x0021,
        tags: 0xffff,
        registers: &[
            (5, 0x8000000000000000, 0x3fff),
            (6, 0xc000000000000000, 0xffff),
            (7, 0xc000000000000000, 0xffff),
        ],
    },
    SlerpVector {
        name: "dot-snan",
        first: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        second: [0x00000000, 0x00000000, 0x00000000, 0x7f812345],
        t: 0x3f000000,
        occupied: false,
        initial_mxcsr: 0x1f80,
        layout: [16, 64, 112],
        output: [0x00000000, 0x00000000, 0x00000000, 0x7fc12345],
        mxcsr: 0x1f81,
        cell: 0x41234567,
        status: 0x4501,
        tags: 0xffff,
        registers: &[
            (6, 0x8000000000000000, 0x3ffe),
            (7, 0x8000000000000000, 0x3ffe),
        ],
    },
    SlerpVector {
        name: "unaligned-alias",
        first: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        second: [0x00000000, 0x00000000, 0x3f800000, 0x00000000],
        t: 0x3f000000,
        occupied: false,
        initial_mxcsr: 0x1f80,
        layout: [17, 67, 65],
        output: [0x00000000, 0x00000000, 0x3f34ff4b, 0x3f3504f3],
        mxcsr: 0x1f80,
        cell: 0x3f7ff800,
        status: 0x0020,
        tags: 0xffff,
        registers: &[
            (5, 0x8000000000000000, 0x3fff),
            (6, 0xb4ff4b0000000000, 0x3ffe),
            (7, 0xb504f30000000000, 0x3ffe),
        ],
    },
    SlerpVector {
        name: "signed-denorm-ftz",
        first: [0x00000001, 0x80000001, 0x80000000, 0x3f800000],
        second: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        t: 0x3f000000,
        occupied: false,
        initial_mxcsr: 0x9f80,
        layout: [16, 64, 112],
        output: [0x00000000, 0x00000000, 0x00000000, 0x3f800000],
        mxcsr: 0x9fb2,
        cell: 0x41234567,
        status: 0x0102,
        tags: 0xffff,
        registers: &[
            (6, 0x8000000000000000, 0x3ffe),
            (7, 0x8000000000000000, 0x3ffe),
        ],
    },
];
fn real_payload(significand: u64, exponent: u16) -> Real {
    let mut value = [0; 10];
    value[..8].copy_from_slice(&significand.to_le_bytes());
    value[8..].copy_from_slice(&exponent.to_le_bytes());
    value
}

#[test]
fn quaternion_15d80_matches_native_vectors() {
    for case in SLERP_VECTORS {
        let [first, second, out] = case.layout;
        let mut buffer = [0xa5; PACKET - BUFFER];
        put_words(&mut buffer[first as usize..], &case.first);
        put_words(&mut buffer[second as usize..], &case.second);
        let mut stack = X87Stack::EMPTY;
        stack.st = std::array::from_fn(|i| real_payload(0x8000_0000_0000_0001 + i as u64, 0x3fff));
        if case.occupied {
            stack.status = 0x3000;
            stack.tags = 0x1fff;
            stack.st[0] = [0; 10];
            stack.st[1] = real_payload(0x8000_0000_0000_0000, 0x3fff);
        }
        let mut actual = packet(
            SLERP,
            call(first, second, [out, case.t, 0, 0]),
            case.initial_mxcsr,
            0x4123_4567,
            &stack,
            &buffer,
        );
        let mut expected = actual.clone();
        put_words(
            &mut expected[CSR * 4..],
            &[
                case.mxcsr,
                out,
                case.cell,
                u32::from(case.status),
                u32::from(case.tags),
            ],
        );
        put_words(&mut expected[BUFFER + out as usize..], &case.output);
        for &(index, significand, exponent) in case.registers {
            expected[ST + index * 10..ST + (index + 1) * 10]
                .copy_from_slice(&real_payload(significand, exponent));
        }
        assert_eq!(run(&mut actual), out, "{} EAX", case.name);
        assert_eq!(actual, expected, "{} full packet", case.name);
    }
}
