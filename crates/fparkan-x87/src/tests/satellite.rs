use crate::{iron3d::project_map, oracle::compare_abi};

// GOG iron3d.dll RVA 0x745f0.
// SHA-256 d1dc4ea8535e2069b0a05c9e8be2724dd438ba44cca7a83007d8b2e50f9e35fa.
fn captured_cases() -> impl Iterator<Item = (Vec<u8>, [i32; 2], u16)> {
    const FRAMES: [[i32; 2]; 2] = [[374, 266], [19, 304]];
    const LIMIT_FRAMES: [[i32; 2]; 2] = [[i32::MAX, i32::MIN]; 2];

    #[rustfmt::skip]
    let cases = [
        // Point, extent bits, layout word, frames, projected pixel, x87 status.
        ([300, 556], 0x44d4_15f5, 0, FRAMES, [424, 177], 0x0020),
        ([300, 556], 0x44d4_15f5, 1, FRAMES, [69, 215], 0x0020),
        ([0, 0], 0x4380_0000, 0, FRAMES, [379, 261], 0x0000),
        ([256, 256], 0x4380_0000, 0xff, FRAMES, [280, 43], 0x0000),
        ([5, 7], 0x4400_0000, 0x100, FRAMES, [381, 257], 0x0020),
        ([-3, -9], 0x4400_0000, 0, FRAMES, [377, 265], 0x0020),
        ([123_456_789, -987_654_321], 0x3fa0_0000, 0x80, FRAMES, [-485_853_160, 408_142_123], 0x0020),
        ([1, -1], 0x0000_0000, 1, FRAMES, [24, 299], 0x0005),
        ([0, 0], 0x8000_0000, 0, FRAMES, [379, 261], 0x0005),
        ([1, -1], 0x7fc0_0000, 1, FRAMES, [24, 299], 0x0001),
        ([777, -691], 0x7f80_0000, 0, FRAMES, [379, 261], 0x0000),
        ([i32::MAX, i32::MIN], 0x0000_0001, 0, FRAMES, [379, 261], 0x0023),
        ([123, 234], 0xc348_0000, 1, FRAMES, [-133, 599], 0x0020),
        ([1, 1], 0x4400_0000, 1, LIMIT_FRAMES, [-2_147_483_644, 2_147_483_643], 0x0020),
        ([91, 91], 0x4560_0000, 0, FRAMES, [386, 254], 0x0020),
    ];

    cases
        .into_iter()
        .map(|(point, extent, layout, frames, pixel, status)| {
            (packet(point, extent, layout, frames), pixel, status)
        })
}

fn packet(
    [x, y]: [i32; 2],
    extent_bits: u32,
    layout_word: u32,
    [[left, bottom], [other_left, other_bottom]]: [[i32; 2]; 2],
) -> Vec<u8> {
    [
        x as u32,
        y as u32,
        extent_bits,
        layout_word,
        left as u32,
        bottom as u32,
        other_left as u32,
        other_bottom as u32,
        0xaaaa_aaaa,
        0xbbbb_bbbb,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .chain(u16::MAX.to_le_bytes())
    .collect()
}

fn apply_projection(packet: &mut [u8]) -> u32 {
    let word = |offset| u32::from_le_bytes(packet[offset..offset + 4].try_into().unwrap());
    let point = [0, 4].map(|offset| word(offset) as i32);
    let extent = f32::from_bits(word(8));
    let layout = packet[12];
    let frames = [[16, 20], [24, 28]].map(|frame| frame.map(|offset| word(offset) as i32));
    let mut output = [32, 36].map(|offset| word(offset) as i32);
    let output_y = std::ptr::from_ref(&output[1]);
    let (result, status) = project_map(point, extent, layout, frames, &mut output);
    assert!(
        std::ptr::eq(result, output_y),
        "returned pointer must alias output Y"
    );

    for (bytes, value) in packet[32..40].chunks_exact_mut(4).zip(output) {
        bytes.copy_from_slice(&value.to_le_bytes());
    }
    packet[40..42].copy_from_slice(&status.to_le_bytes());
    36 // The oracle encodes EAX as the offset of output Y in the packet.
}

#[test]
fn map_projection_matches_captured_results() {
    for (index, (mut packet, pixel, status)) in captured_cases().enumerate() {
        let eax = apply_projection(&mut packet);
        let [x, y] = [32, 36]
            .map(|offset| i32::from_le_bytes(packet[offset..offset + 4].try_into().unwrap()));
        let sw = u16::from_le_bytes(packet[40..42].try_into().unwrap());
        assert_eq!(
            (eax, [x, y], sw),
            (36, pixel, status),
            "vector {}",
            index + 1
        );
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn map_projection_matches_original() {
    let mut state = 0xbb67_ae85_u32;
    let mut word = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    };
    let mut inputs: Vec<_> = captured_cases().map(|(packet, _, _)| packet).collect();
    inputs.extend((0..256).map(|index| {
        let point = [word() as i32, word() as i32];
        let bits = word();
        // Sample raw binary32 encodings and three ranges for the reciprocal.
        let extent = match index % 4 {
            0 => bits,
            1 => (bits & 0x807f_ffff) | 0x4480_0000,
            2 => (bits & 0x807f_ffff) | 0x3200_0000,
            _ => (bits & 0x807f_ffff) | 0x5600_0000,
        };
        let mut layout = word();
        if index % 4 == 0 {
            layout &= !0xff;
        }
        let frames = [
            [word() as i32, word() as i32],
            [word() as i32, word() as i32],
        ];
        packet(point, extent, layout, frames)
    }));
    compare_abi(
        "iron3d.dll",
        0x745f0,
        0x10a5f8,
        "satellite",
        &inputs,
        apply_projection,
    );
}
