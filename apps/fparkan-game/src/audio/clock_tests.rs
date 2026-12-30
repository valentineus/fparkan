use super::VariationClockRecord;

fn words(samples: [u64; 2]) -> [u32; 6] {
    let mut calls = 0;
    let mut clock = || {
        let sample = samples[calls];
        calls += 1;
        sample
    };
    let [a, b, c] = VariationClockRecord::initialize_62370(&mut clock).0;
    let [d, e, f] = VariationClockRecord::initialize_62370(&mut clock).0;
    assert_eq!(calls, 2);
    [a, b, c, d, e, f]
}

#[test]
fn clock_records_keep_separate_low_words_in_creation_order() {
    assert_eq!(
        words([0x1234_5678_9abc_def0, 0xfedc_ba98_7654_3210]),
        [0x9abc_def0, 0x3780_0000, 0, 0x7654_3210, 0x3780_0000, 0]
    );
    assert_eq!(
        words([u64::MAX, 0x8000_0000_0000_0000]),
        [u32::MAX, 0x3780_0000, 0, 0, 0x3780_0000, 0]
    );
}

#[test]
#[ignore = "requires the x86 iron3d clock oracle and GOG iron3d.dll"]
fn clock_records_match_gog_controlled_counter() {
    let mut samples = vec![
        [0, 0],
        [u64::MAX, 0x8000_0000_0000_0000],
        [0x1234_5678_9abc_def0, 0xfedc_ba98_7654_3210],
    ];
    let mut state = 0x62370_u64;
    for _ in 0..256 {
        let pair = std::array::from_fn(|_| {
            state = state.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
            state
        });
        samples.push(pair);
    }
    let inputs: Vec<_> = samples
        .iter()
        .map(|pair| {
            let mut packet: Vec<u8> = pair.iter().flat_map(|v| v.to_le_bytes()).collect();
            packet.extend([0; 24]);
            packet
        })
        .collect();
    let exe = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/iron3d-clock/iron3d-clock.exe");
    let results =
        super::oracle::standalone_results(std::process::Command::new(exe), 16, 24, &inputs);
    assert_eq!(results.len(), samples.len());
    for ((_, packet), pair) in results.iter().zip(samples) {
        let expected: Vec<u8> = words(pair).into_iter().flat_map(u32::to_le_bytes).collect();
        assert_eq!(&packet[16..], expected, "counter samples {pair:x?}");
    }
}
