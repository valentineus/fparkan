#[test]
#[ignore = "requires GOG ai.dll and the x86 oracle"]
fn condition_trace_matches_gog_handlers() {
    // ai.dll SHA-256 c19cd6cd31cd2896f8c4ba0f0e700dd3408aec8182daaf4863d98a7d233a2abc.
    // Handler20 (0x93aa) and Handler27 (0x94f1) insert at 0x5530 -> 0x6cb0 -> 0x6ef0.
    // The oracle then evaluates the recorded condition through 0x4ee0 -> 0x5180.

    // Completion flag, remaining count, kind, counter, cursor.
    const COMPLETE: [u32; 5] = [1, 0, 0, 99, 0];
    const INCOMPLETE: [u32; 5] = [0, 1, 9, 99, 1];

    // Input: tag, subtype, payload, present, busy, reply, owner.
    // Output: called slots (last call in the low byte), key, completion snapshot.
    let vectors: [([u32; 7], u32, u32, [u32; 5]); 25] = [
        ([1, 0, 29, 0, 0, 0, 0], 0x1c, 29, COMPLETE),
        ([1, 0, 29, 1, 0, 0, 0], 0x1c, 29, INCOMPLETE),
        ([2, 0, 29, 0, 0, 0, 0], 0x1c, 29, INCOMPLETE),
        ([2, 0, 29, 1, 0, 0, 0], 0x1c10, 29, COMPLETE),
        ([2, 0, 29, 1, 1, 1, 0], 0x001c_1018, 29, COMPLETE),
        ([2, 0, 29, 1, 1, 19, 0], 0x001c_1018, 29, COMPLETE),
        ([2, 0, 29, 1, 1, 18, 0], 0x001c_1018, 29, COMPLETE),
        ([2, 0, 29, 1, 1, 2, 0], 0x001c_1018, 29, INCOMPLETE),
        ([3, 0, 29, 1, 0, 0, 3], 0x1c44, 29, COMPLETE),
        ([3, 0, 29, 1, 0, 0, 4], 0x1c44, 29, INCOMPLETE),
        ([3, 0, 29, 0, 0, 0, 0], 0x1c, 29, INCOMPLETE),
        ([4, 1, 0, 1, 0, 0, 0], 0x1c, 0x8123_4567, INCOMPLETE),
        ([4, 1, 0, 0, 0, 0, 0], 0x1c, 0x8123_4567, COMPLETE),
        ([5, 1, 0, 0, 0, 0, 0], 0x1c, 0x8123_4567, COMPLETE),
        ([5, 1, 0, 1, 0, 0, 0], 0x1c10, 0x8123_4567, COMPLETE),
        ([5, 1, 0, 1, 1, 0, 0], 0x1c10, 0x8123_4567, INCOMPLETE),
        ([0, 0, 29, 0, 0, 0, 0], 0, 0, INCOMPLETE),
        ([6, 0, 29, 0, 0, 0, 0], 0, 0, INCOMPLETE),
        ([1, 1, 29, 0, 0, 0, 0], 0, 0, INCOMPLETE),
        ([2, 1, 29, 0, 0, 0, 0], 0, 0, INCOMPLETE),
        ([3, 1, 29, 0, 0, 0, 0], 0, 0, INCOMPLETE),
        ([4, 0, 29, 0, 0, 0, 0], 0, 0, INCOMPLETE),
        ([5, 0, 29, 0, 0, 0, 0], 0, 0, INCOMPLETE),
        ([4, 1, 2, 0, 0, 0, 0], 0, 0, INCOMPLETE),
        ([5, 1, 2, 0, 0, 0, 0], 0, 0, INCOMPLETE),
    ];
    let inputs = vectors.map(|(input, ..)| {
        input
            .into_iter()
            .chain([0; 13])
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>()
    });

    for entry in [0x93aa, 0x94f1] {
        super::oracle::compare_abi("ai.dll", entry, 0x550b4, "aicondition", &inputs, |packet| {
            let index = inputs
                .iter()
                .position(|input| input.as_slice() == &*packet)
                .unwrap();
            let ([tag, subtype, payload, ..], calls, key, snapshot) = vectors[index];
            // Handler flag, count, copied condition, initial completion, calls, key.
            let trace = [0, 1, tag, subtype, payload, 0, calls, key];
            for (bytes, word) in packet[28..]
                .chunks_exact_mut(4)
                .zip(trace.into_iter().chain(snapshot))
            {
                bytes.copy_from_slice(&word.to_le_bytes());
            }
            0
        });
    }
}
