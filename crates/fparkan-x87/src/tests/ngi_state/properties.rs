use proptest::prelude::*;

use super::{packet, Packet, BLEND, CACHE, FAILURE, GET, RENDERER, SET};
use crate::{ngi32::state::BLEND_PAIRS, oracle, property};

fn compare_packets<S: Strategy>(rva: u32, strategy: S, encode: impl Fn(S::Value) -> Packet) {
    property::compare(
        &format!("Ngi32.dll RVA {rva:#x}"),
        property::seed(u64::from(rva)),
        1024,
        strategy,
        |example| {
            encode(example)
                .map(u32::to_le_bytes)
                .as_flattened()
                .to_vec()
        },
        |inputs| oracle::original_results("Ngi32.dll", rva, 0x3a464, "ngidraw", inputs),
        |bytes| super::run(rva, bytes),
    );
}

fn device_reply() -> impl Strategy<Value = u32> {
    prop_oneof![Just(0), Just(FAILURE), any::<u32>()]
}

#[derive(Clone, Debug)]
enum SetScenario {
    NoDevice,
    Locked(u8),
    CacheHit,
    CacheMiss,
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn generated_set_matches_original() {
    let scenario = prop_oneof![
        Just(SetScenario::NoDevice),
        (1_u8..=u8::MAX).prop_map(SetScenario::Locked),
        Just(SetScenario::CacheHit),
        Just(SetScenario::CacheMiss),
    ];
    compare_packets(
        SET,
        (
            0_u32..=155,
            scenario,
            any::<u32>(),
            any::<u32>(),
            device_reply(),
            any::<u32>(),
            any::<u32>(),
        ),
        |(state, scenario, value, cached, reply, hresult, eax)| {
            let mut words = packet(state);
            words[0] = u32::from(!matches!(scenario, SetScenario::NoDevice));
            words[2] = value;
            words[4] = reply;
            words[5] = hresult;
            words[22] = eax;

            let state = state as usize;
            words[CACHE + state] = match scenario {
                SetScenario::CacheHit => value,
                SetScenario::CacheMiss if cached == value => cached ^ 1,
                _ => cached,
            };
            let flag = match scenario {
                SetScenario::Locked(flag) => u32::from(flag),
                _ => 0,
            };
            let shift = 8 * (state % 4);
            let flags = &mut words[RENDERER + 227 + state / 4];
            *flags = (*flags & !(0xff << shift)) | (flag << shift);
            words
        },
    );
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn generated_get_matches_original() {
    let state = prop_oneof![
        Just(-71_i32),
        -71_i32..=155,
        Just(155),
        Just(156),
        156_i32..=i32::MAX,
        Just(i32::MAX),
    ];
    compare_packets(
        GET,
        (state, any::<u32>(), any::<u32>()),
        |(state, output, cached)| {
            let mut words = packet(state as u32);
            words[3] = output;
            if state < 156 {
                words[RENDERER + (71 + state) as usize] = cached;
            }
            words
        },
    );
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn generated_blend_matches_original() {
    compare_packets(
        BLEND,
        (
            0_u32..=5,
            prop_oneof![0_u32..=5, any::<u32>()],
            device_reply(),
            any::<u32>(),
            0_u8..32,
        ),
        |(mode, previous, reply, hresult, hits)| {
            let mut words = packet(mode);
            words[4] = reply;
            words[5] = hresult;
            words[RENDERER + 61] = previous;

            let start = 5 + 5 * mode as usize;
            for (index, &(state, value)) in BLEND_PAIRS[start..start + 5].iter().enumerate() {
                words[CACHE + state as usize] = if hits & (1 << index) != 0 {
                    value
                } else {
                    value ^ 1
                };
            }
            words
        },
    );
}
