use super::read::{Spawn, Tick};
use crate::{loaded_mission_object_drafts, Engine};

// Behavior.dll RVA 0x4ce3c and Terrain.dll RVA 0x5884f in the GOG build.
// F^(2^bit) flips bit 'bit' while leaving all lower bits alone. Squaring
// the affine map gives the next power. This measures distance modulo 2^32,
// not a call count if a stream has been reseeded or made a full turn.
pub(super) fn distance(mut state: u32, target: u32) -> u32 {
    let (mut a, mut b) = (0x343fdu32, 0x269ec3u32);
    let mut steps = 0;
    for bit in 0..32 {
        let mask = 1 << bit;
        if (state ^ target) & mask != 0 {
            state = state.wrapping_mul(a).wrapping_add(b);
            steps |= mask;
        }
        b = b.wrapping_mul(a.wrapping_add(1));
        a = a.wrapping_mul(a);
    }
    assert_eq!(state, target);
    steps
}

pub(super) fn report(previous: Option<&Tick>, tick: &Tick, rust_before: u32, rust: u32) {
    let index = tick.index;
    let native = tick.rng[0];
    // The GOG Behavior.dll image contains 1 at RVA 0x63c1c.
    let start = previous.map_or(1, |p| p.rng[0]);
    let terrain = previous.map(|p| distance(p.rng[1], tick.rng[1]));
    let mut at = start;
    if let Some(calls) = previous
        .and_then(|p| p.spawns.as_ref())
        .filter(|v| !v.is_empty())
    {
        for call in calls {
            eprintln!(
                "before tick {index} iron3d.dll RVA 0x77970: queue={:08x} clan={} path={} Behavior={:08x} distance={}",
                call.queue, call.clan, call.path, call.rng, distance(at, call.rng)
            );
            at = call.rng;
        }
        eprintln!(
            "before tick {index} Behavior distance after final spawn entry={}",
            distance(at, native)
        );
    }
    eprintln!(
        "RNG distance to tick {index}: Behavior GOG={} FParkan={} Terrain GOG={terrain:?}",
        distance(start, native),
        distance(rust_before, rust)
    );
}

pub(super) fn compare_calls(tick: &Tick, queue: u32, engine: &Engine) -> Option<String> {
    let Some(expected) = &tick.spawns else {
        return Some(
            "Missing SPAWNS blocks for reinforcement comparison. Re-export native.log.".into(),
        );
    };
    let mut actual = Vec::new();
    if let Some(live) = &engine.autodemo_reinforcements {
        let drafts = loaded_mission_object_drafts(engine).expect("loaded AutoDemo drafts");
        for &(clan, index) in &live.trace_calls {
            actual.push(Spawn {
                queue,
                clan: u32::from(clan),
                rng: live.trace_behavior_rng,
                path: String::from_utf8(drafts[index].resource_name_raw.clone())
                    .expect("AutoDemo DAT path"),
            });
        }
    }
    (expected != &actual).then(|| {
        format!(
            "tick {} iron3d.dll RVA 0x77970: spawn calls GOG={expected:?} FParkan={actual:?}",
            tick.index
        )
    })
}

#[test]
fn stream_distance_matches_consecutive_dll_calls_and_wraps() {
    for (from, to, expected) in [
        (1, 0xf342_ecd1, 167696),
        (1, 0xc823_f683, 2),
        (0xf342_ecd1, 0xc5f4_cb51, 128),
        (0xc5f4_cb51, 0xccad_ffba, 243),
        (0xccad_ffba, 0xd450_dd59, 821),
        (0xd450_dd59, 0xb21c_bd56, 519),
        (0xc5f4_cb51, 0xb21c_bd56, 1583),
        (0x05a7_2c61, 0xc6bd_591a, 3),
        (0, 0, 0),
        (0x0029_e2c0, 1, u32::MAX),
        (1, 0x8000_0001, 1 << 31),
    ] {
        assert_eq!(distance(from, to), expected);
        assert_eq!(distance(to, from), expected.wrapping_neg());
    }
}
