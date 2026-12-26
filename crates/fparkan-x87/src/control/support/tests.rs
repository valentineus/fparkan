use super::*;
use std::convert::Infallible;

// Request: point[3], output[5], query-6 controls[20], scene controls[6],
// query-10 controls[20], initial SW/TW and 80 register bytes.
// Query controls hold EAX, a nine-bit reply write mask and nine values,
// then an eight-bit request write mask and eight values.
// Reply: count, three 54-word events, output[5], SW/TW and registers.
const REQUEST: usize = 300;
const RESPONSE: usize = 756;
const STATE: usize = 163;

fn base() -> [u32; 75] {
    let mut q = [0; 75];
    q[..3].copy_from_slice(&[0x3f80_0000, 0xc000_0000, 0]);
    q[3..8].copy_from_slice(&[11, 22, 33, 44, 55]);
    q[8] = 1;
    q[9] = 0x1ff;
    q[10..19].copy_from_slice(&[100, 101, 102, 103, 104, 0x3f80_0000, 0, 0x3f80_0000, 42]);
    q[28] = 1;
    q[29] = 8;
    q[33] = 0x4000_0000;
    q[34] = 1;
    q[35] = 0x1ff;
    q[36..45].copy_from_slice(&[200, 201, 202, 203, 204, 0, 0, 0x4040_0000, 43]);
    q[54] = 0xffff_0000;
    q
}

fn stack_words(out: &mut [u32], stack: &X87Stack) {
    out[0] = u32::from(stack.status) | (u32::from(stack.tags) << 16);
    for (word, bytes) in out[1..]
        .iter_mut()
        .zip(stack.st.as_flattened().chunks_exact(4))
    {
        *word = u32::from_le_bytes(bytes.try_into().unwrap());
    }
}

struct Fixture {
    q: [u32; 75],
    events: Vec<[u32; 54]>,
}

impl Fixture {
    fn event(
        &mut self,
        stack: &X87Stack,
        kind: u32,
        arg: u32,
        published: &[u32; 5],
    ) -> &mut [u32; 54] {
        let mut event = [0; 54];
        event[0] = kind;
        event[1] = arg;
        event[24..29].copy_from_slice(published);
        stack_words(&mut event[33..], stack);
        self.events.push(event);
        self.events.last_mut().unwrap()
    }
}

impl SupportHost for Fixture {
    type Error = Infallible;

    fn query(
        &mut self,
        stack: &mut X87Stack,
        selector: u32,
        point: &[u32; 3],
        zero: u32,
        request: &mut [u32; 8],
        reply: &mut SupportReply,
        published: &[u32; 5],
    ) -> Result<u32, Self::Error> {
        assert_eq!(zero, 0);
        let mut known = 0x1f;
        let event = self.event(stack, 1, selector, published);
        event[3..6].copy_from_slice(point);
        event[6..14].copy_from_slice(request);
        event[15..20].copy_from_slice(&reply.key);
        for (i, value) in reply
            .hit
            .iter()
            .chain(std::iter::once(&reply.distance))
            .enumerate()
        {
            if let Some(value) = value {
                known |= 1 << (5 + i);
                event[20 + i] = *value;
            }
        }
        event[14] = known;
        let at = if selector == 6 {
            8
        } else {
            assert_eq!(selector, 10);
            34
        };
        let mask = self.q[at + 1];
        for (i, value) in reply.key.iter_mut().enumerate() {
            if mask & (1 << i) != 0 {
                *value = self.q[at + 2 + i];
            }
        }
        for (i, value) in reply
            .hit
            .iter_mut()
            .chain(std::iter::once(&mut reply.distance))
            .enumerate()
        {
            if mask & (1 << (5 + i)) != 0 {
                *value = Some(self.q[at + 7 + i]);
            }
        }
        for (i, value) in request.iter_mut().enumerate() {
            if self.q[at + 11] & (1 << i) != 0 {
                *value = self.q[at + 12 + i];
            }
        }
        Ok(self.q[at])
    }

    fn scene_extent(
        &mut self,
        stack: &mut X87Stack,
        mode: u32,
        extent: &mut [u32; 4],
        published: &[u32; 5],
    ) -> Result<u32, Self::Error> {
        let event = self.event(stack, 2, mode, published);
        event[29..33].copy_from_slice(extent);
        for (i, value) in extent.iter_mut().enumerate() {
            if self.q[29] & (1 << i) != 0 {
                *value = self.q[30 + i];
            }
        }
        Ok(self.q[28])
    }
}

fn run(q: [u32; 75]) -> Vec<u32> {
    let mut stack = X87Stack {
        status: q[54] as u16,
        tags: (q[54] >> 16) as u16,
        ..X87Stack::EMPTY
    };
    for (dest, word) in stack
        .st
        .as_flattened_mut()
        .chunks_exact_mut(4)
        .zip(&q[55..])
    {
        dest.copy_from_slice(&word.to_le_bytes());
    }
    let point = q[..3].try_into().unwrap();
    let mut published = q[3..8].try_into().unwrap();
    let mut fixture = Fixture {
        q,
        events: Vec::new(),
    };
    surface_support_195a0(&mut stack, &mut fixture, &point, &mut published).unwrap();
    assert!(fixture.events.len() <= 3);
    let mut out = vec![0; 189];
    out[0] = fixture.events.len() as u32;
    for (i, event) in fixture.events.iter().enumerate() {
        out[1 + i * 54..1 + (i + 1) * 54].copy_from_slice(event);
    }
    out[STATE..STATE + 5].copy_from_slice(&published);
    stack_words(&mut out[STATE + 5..], &stack);
    out
}

fn packet(q: [u32; 75]) -> Vec<u8> {
    let mut bytes: Vec<_> = q.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    let q =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()));
    for (dst, word) in bytes[REQUEST..].chunks_exact_mut(4).zip(run(q)) {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let mut command = std::process::Command::new(
        std::env::var_os("FPARKAN_CONTROL_SUPPORT_ORACLE").expect("set native oracle path"),
    );
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    command.arg(std::path::Path::new(&root).join("AniMesh.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn vectors() -> Vec<[u32; 75]> {
    let mut cases = Vec::new();
    for first in [0, 1, 0x10000] {
        for second in [0, 1, 0x8000_0000] {
            for (z, extent) in [
                (0x3f80_0000, 0x4000_0000),
                (0x4000_0000, 0x4000_0000),
                (0x4040_0000, 0x4000_0000),
                (0x7fc1_2345, 0x4000_0000),
                (0x7f81_2345, 0x4000_0000),
                (1, 0),
                (0x8000_0001, 0),
                (0x7f80_0000, 0x7f80_0000),
                (0x8000_0000, 0),
            ] {
                let mut q = base();
                q[8] = first;
                q[17] = z;
                q[33] = extent;
                q[34] = second;
                q[19] = 0x81;
                q[20] = 0x1122_3344;
                q[27] = 0x5566_7788;
                q[45] = 0x42;
                q[47] = 0x2233_4455;
                q[53] = 0x6677_8899;
                cases.push(q);
            }
        }
    }
    let mut zero_extent = base();
    zero_extent[29] = 0;
    cases.push(zero_extent);
    cases
}

#[test]
fn publication_and_reused_query_buffers_follow_native_order() {
    let mut q = base();
    q[17] = 0x4000_0000;
    q[19] = 0x81;
    q[20] = 123;
    q[27] = 456;
    q[34] = 0;
    let out = run(q);
    assert_eq!(out[0], 3);
    assert_eq!(&out[STATE..STATE + 5], &[100, 101, 102, 103, 104]);
    let scene = &out[55..109];
    assert_eq!(&scene[..3], &[2, 2, 0]);
    assert_eq!(&scene[24..29], &[100, 101, 102, 103, 104]);
    assert_eq!(&scene[29..33], &[0; 4]);
    let fallback = &out[109..163];
    assert_eq!(&fallback[..3], &[1, 10, 0]);
    assert_eq!(fallback[6], 123);
    assert_eq!(fallback[13], 456);
    assert_eq!(fallback[14], 0x1ff);
    assert_eq!(&fallback[20..24], &[0x3f80_0000, 0, 0x4000_0000, 42]);
    assert_eq!(&fallback[24..29], &[100, 101, 102, 103, 104]);
}

#[test]
fn failed_first_query_retains_every_written_reply_word() {
    let mut q = base();
    q[8] = 0;
    q[34] = 0;
    q[10..19].copy_from_slice(&[11, 12, 13, 14, 15, 16, 17, 18, 19]);
    let out = run(q);
    assert_eq!(out[0], 2);
    let fallback = &out[55..109];
    assert_eq!(&fallback[..3], &[1, 10, 0]);
    assert_eq!(fallback[14], 0x1ff);
    assert_eq!(&fallback[15..24], &[11, 12, 13, 14, 15, 16, 17, 18, 19]);
    assert_eq!(&out[STATE..STATE + 5], &[11, 22, 33, 44, 55]);
}

#[test]
fn unordered_returns_first_hit_and_equal_queries_again() {
    let mut q = base();
    q[17] = 0x7f81_2345;
    assert_eq!(run(q)[0], 2);
    q[17] = 0x4000_0000;
    assert_eq!(run(q)[0], 3);
    q[8] = 0;
    q[34] = 0;
    let out = run(q);
    assert_eq!(out[0], 2);
    assert_eq!(&out[STATE..STATE + 5], &[11, 22, 33, 44, 55]);
}

#[test]
fn missing_written_z_is_reported_after_publication_and_scene() {
    let mut q = base();
    q[9] = 0x1f;
    let mut fixture = Fixture {
        q,
        events: Vec::new(),
    };
    let mut published = q[3..8].try_into().unwrap();
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        surface_support_195a0(&mut stack, &mut fixture, &[0; 3], &mut published),
        Err(SupportError::MissingHitZ)
    );
    assert_eq!(published, [100, 101, 102, 103, 104]);
    assert_eq!(fixture.events.len(), 2);
    assert_eq!(fixture.events[1][0], 2);
}

#[test]
#[ignore = "requires the x86 GOG control_support oracle"]
fn native_vectors() {
    let cases = vectors();
    let inputs: Vec<_> = cases.iter().copied().map(packet).collect();
    let results = original(&inputs);
    for (q, (input, (eax, expected))) in cases.iter().zip(inputs.iter().zip(results)) {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), eax);
        let difference = actual.iter().zip(&expected).position(|(a, b)| a != b);
        assert_eq!(
            difference, None,
            "input {q:08x?}, first differing byte {difference:?}"
        );
    }
}

fn float_word() -> impl proptest::strategy::Strategy<Value = u32> {
    use proptest::prelude::*;
    prop_oneof![
        6 => any::<u32>(),
        1 => Just(0), 1 => Just(0x8000_0000),
        1 => Just(1), 1 => Just(0x8000_0001),
        1 => Just(0x7f80_0000), 1 => Just(0xff80_0000),
        1 => Just(0x7fc1_2345), 1 => Just(0x7f81_2345),
    ]
}

fn cases_strategy() -> impl proptest::strategy::Strategy<Value = [u32; 75]> {
    use proptest::prelude::*;
    (
        prop::collection::vec(float_word(), 54),
        prop_oneof![Just(0), Just(1), Just(0x10000), any::<u32>()],
        prop_oneof![Just(0), Just(1), Just(0x8000_0000), any::<u32>()],
        0u32..512,
        0u32..512,
        0u32..256,
        0u32..256,
        0u32..16,
        0usize..8,
        0usize..8,
        0usize..5,
        any::<u16>(),
    )
        .prop_map(
            |(
                words,
                first,
                second,
                mask6,
                mask10,
                req6,
                req10,
                scene,
                depth,
                top,
                pattern,
                flags,
            )| {
                let mut q = base();
                q[..54].copy_from_slice(&words);
                q[8] = first;
                q[34] = second;
                // A successful first query must provide the Z that the native reads.
                q[9] = mask6 | if first != 0 { 0x80 } else { 0 };
                q[35] = mask10;
                q[19] = req6;
                q[45] = req10;
                q[29] = scene;
                let reals = [
                    ([0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f], 0u16),
                    ([0, 0, 0, 0, 0, 0, 0, 0x80, 0, 0xc0], 0),
                    ([0, 0, 0, 0, 0, 0, 0, 0, 0, 0x80], 1),
                    ([0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x7f], 2),
                    ([0x45, 0x23, 1, 0, 0, 0, 0, 0xc0, 0xff, 0x7f], 2),
                ];
                let mut stack = X87Stack {
                    status: ((top as u16) << 11) | (flags & 0x473f),
                    ..X87Stack::EMPTY
                };
                for i in 0..8 {
                    let (value, tag) = reals[(pattern + i) % reals.len()];
                    stack.st[i] = value;
                    if i < depth {
                        let shift = 2 * ((top + i) & 7);
                        stack.tags = (stack.tags & !(3 << shift)) | (tag << shift);
                    }
                }
                q[54] = u32::from(stack.status) | (u32::from(stack.tags) << 16);
                for (word, bytes) in q[55..]
                    .iter_mut()
                    .zip(stack.st.as_flattened().chunks_exact(4))
                {
                    *word = u32::from_le_bytes(bytes.try_into().unwrap());
                }
                q
            },
        )
}

#[test]
#[ignore = "requires the x86 GOG control_support oracle"]
fn native_properties() {
    crate::property::compare(
        "Control.dll RVA 0x195a0",
        crate::property::seed(0x195a0),
        1024,
        cases_strategy(),
        packet,
        original,
        run_packet,
    );
}
