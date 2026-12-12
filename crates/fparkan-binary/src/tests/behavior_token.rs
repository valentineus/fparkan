use crate::behavior::scan_expression_token;
use crate::oracle::compare_abi;

// Input without the final NUL, token, offset after skipping separators.
const VECTORS: &[(&[u8], &[u8], u32)] = &[
    (b"", b"", 0),
    (b" \t\r", b"", 3),
    (b"\x80\xff\t.5+2", b"", 3),
    (b"0.5e-2 +3", b"0.5e-2", 7),
    (b"1e+.E-3.4.5", b"1e+.E-3.4", 9),
    (b"22+33", b"22", 2),
    (b"13-5", b"13", 2),
    (b"2e3+2", b"2e3", 3),
    (b"3e.-4", b"3e.", 3),
    (b"9.8.7", b"9.8", 3),
    (b"1A", b"1", 1),
    (b"1E+eE-4", b"1E+eE-4", 7),
    (b"- 12", b"-", 2),
    (b"^\t x", b"^", 3),
    (b"|\xff\x7f", b"|", 2),
    (b"a^b9_Z\\[`]  \x80+", b"a^b9_Z\\[`]", 13),
    (b"@abc", b"", 0),
    (b":", b"", 0),
    (b"_", b"_", 1),
    (b"Z90+", b"Z90", 3),
    (b"  \x80\xff A\x81B", b"A", 7),
    (b"1.2 \n\xff", b"1.2", 6),
    (b"*", b"*", 1),
    (b"/X", b"/", 1),
    (b"!", b"!", 1),
    (b"z{", b"z", 1),
    (b"A\0after", b"A", 1),
    (b"55e++", b"55e+", 4),
    (b"4e3.6-7", b"4e3.6", 5),
    (b"1.2e3.4+5", b"1.2e3.4", 7),
    (b"2E-0.4  ", b"2E-0.4", 8),
    (b"0", b"0", 1),
    (b"a", b"a", 1),
    (b"|", b"|", 1),
];

#[test]
fn matches_captured_tokens_and_offsets() {
    for &(source, token, offset) in VECTORS {
        let mut input = source.to_vec();
        input.push(0);
        let mut output = vec![0xa5; input.len()];
        let mut expected = output.clone();
        expected[..token.len()].copy_from_slice(token);
        expected[token.len()] = 0;
        let mut next = u32::MAX;
        assert_eq!(scan_expression_token(&input, &mut output, &mut next), 1);
        assert_eq!((output, next), (expected, offset), "{source:?}");
    }
}

#[test]
#[ignore = "requires GOG Behavior.dll"]
fn matches_original() {
    let mut packets = Vec::new();
    let mut add = |source: &[u8]| {
        let mut packet = source.to_vec();
        packet.push(0);
        packet.resize(2 * packet.len(), 0xa5);
        packet.extend_from_slice(&[0xcc; 4]);
        packets.push(packet);
    };
    for &(source, _, _) in VECTORS {
        add(source);
    }
    // Exhaust the signed byte tests at the start and inside each scanner loop.
    for b in 0..=255 {
        add(&[b, b'X']);
        add(&[b'A', b, b'1']);
        add(&[b'2', b, b'1']);
        add(&[b'3', b'E', b, b'1']);
        add(&[b'|', b, b'1']);
    }
    compare_abi("Behavior.dll", 0x48240, 0, "btoken", &packets, |bytes| {
        let size = (bytes.len() - 4) / 2;
        let (input, tail) = bytes.split_at_mut(size);
        let (output, cursor) = tail.split_at_mut(size);
        let mut next = u32::from_le_bytes(cursor.try_into().unwrap());
        let value = scan_expression_token(input, output, &mut next);
        cursor.copy_from_slice(&next.to_le_bytes());
        value
    });
}
