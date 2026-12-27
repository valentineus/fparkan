use super::*;
use crate::tests::{synthetic_component_control, synthetic_control_record};
use crate::{append_effective_control_device, apply_effective_control_override};
use fparkan_assets::PreparedControlEffectSection;
use fparkan_x87::X87Stack;
use proptest::prelude::*;

mod schedule;

#[test]
fn into_keeps_the_first_camera_track_on_the_physical_receiver() {
    let mut first = synthetic_control_record(4, 0xabc, 0, None);
    first.values = vec![1, 2];
    let mut second = synthetic_control_record(4, 0xdef, 0x8000_0000, Some(0x100));
    second.values = vec![5, 7];
    let mut stack = X87Stack::EMPTY;
    let source =
        synthetic_component_control(0, vec![first.clone()], PreparedControlEffectSection::Absent);
    let into = synthetic_component_control(
        1,
        vec![second.clone()],
        PreparedControlEffectSection::Absent,
    );
    let mut devices = Vec::new();
    let mut reader = isolated_reader(&mut stack);
    append_effective_control_device(&mut devices, 0, 0xabc, 0, 0, &source, &first, &mut reader)
        .unwrap();
    let device = &mut devices[0];
    assert_eq!(device.timeline_schedule, DEVICE_SCHEDULE_218B0);
    assert_eq!(device.native_word_50_bits, Some(0x200));
    apply_effective_control_override(device, None, &second, 1, 0, &into, &mut reader).unwrap();
    assert_eq!(device.key, 0xabc);
    assert_eq!(device.native_word_50_bits, Some(0x100));
    assert_eq!(device.descriptor.values, [5, 7]);
    assert_eq!(
        device
            .timeline_tracks
            .iter()
            .map(|row| row.binding)
            .collect::<Vec<_>>(),
        [1, 2, 5, 7]
    );
}

#[test]
fn physical_rows_survive_into_key_mode_and_nonempty_string_changes() {
    let mut first = synthetic_control_record(4, 0xabc, 0, None);
    first.values = vec![1, 2];
    first.string_bytes = b"abc".to_vec();
    let mut second = synthetic_control_record(4, 0xdef, 0x8000_0000, Some(0x100));
    second.values = vec![5, 7];
    second.string_bytes = b"wxyz".to_vec();
    let mut stack = X87Stack::EMPTY;
    let mut reader = isolated_reader(&mut stack);
    reader.base = 7;
    let source =
        synthetic_component_control(0, vec![first.clone()], PreparedControlEffectSection::Absent);
    let into = synthetic_component_control(
        1,
        vec![second.clone()],
        PreparedControlEffectSection::Absent,
    );
    let mut devices = Vec::new();
    assert_eq!(
        append_effective_control_device(&mut devices, 0, 0xabc, 0, 0, &source, &first, &mut reader)
            .unwrap(),
        0xc0
    );
    let device = &mut devices[0];
    device.timeline_tracks[0].current = 0x3f40_0000;
    device.timeline_tracks[0].wrap = 1;
    device.timeline_schedule.clock.start_ms = 0x44fa_0000;
    device.timeline_schedule.ready = 0;
    let old_text = device.record_text.as_ref().unwrap().as_ptr();
    assert_eq!(
        apply_effective_control_override(device, None, &second, 1, 0, &into, &mut reader).unwrap(),
        0xc1
    );
    assert_eq!(
        device
            .timeline_tracks
            .iter()
            .map(|row| row.binding)
            .collect::<Vec<_>>(),
        [8, 9, 5, 7]
    );
    assert_eq!(device.timeline_tracks[0].current, 0x3f40_0000);
    assert_eq!(device.timeline_tracks[0].wrap, 1);
    assert_eq!(device.timeline_schedule.clock.start_ms, 0x44fa_0000);
    assert_eq!(device.timeline_schedule.ready, 0);
    assert_eq!(device.record_text.as_deref(), Some(b"abc\0".as_slice()));
    assert_eq!(device.record_text.as_ref().unwrap().as_ptr(), old_text);
    assert_eq!(device.coefficient_bits.unwrap()[0], 0x8000_0000);
    assert_eq!(device.descriptor, second);
    assert_eq!(device.factory_provenance.unit_component_index, 0);
    assert_eq!(device.descriptor_provenance.unit_component_index, 1);
}

const REQUEST: usize = 51 * 4;
const SNAPSHOT: usize = 86 * 4;
const RESPONSE: usize = 2 * SNAPSHOT;
type Block = (u32, u32, [u32; 16], Vec<u32>);

fn encode((base, first, second): (u32, Block, Block)) -> Vec<u8> {
    let mut input = vec![base];
    for (key, mode, coefficients, values) in [first, second] {
        input.extend([key, mode]);
        input.extend(coefficients);
        input.push(values.len() as u32);
        let end = input.len() + 6;
        input.extend(values);
        input.resize(end, 0);
    }
    let mut bytes: Vec<_> = input.into_iter().flat_map(u32::to_le_bytes).collect();
    assert_eq!(bytes.len(), REQUEST);
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn execute(packet: &mut [u8]) -> u32 {
    let (q, a) = packet.split_at_mut(REQUEST);
    let word = |i: usize| u32::from_le_bytes(q[4 * i..4 * i + 4].try_into().unwrap());
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3f80_0000);
    stack.fld_m80([0x35, 0xc2, 0x68, 0x21, 0xa2, 0xda, 0x0f, 0xc9, 0x00, 0x40]);
    let original = stack;
    let mut reader = isolated_reader(&mut stack);
    reader.base = word(0);
    let mut devices = Vec::new();
    for (i, snapshot) in a.chunks_exact_mut(SNAPSHOT).enumerate() {
        let at = 1 + 25 * i;
        let key = word(at);
        let count = word(at + 18);
        let mut row = synthetic_control_record(4, key, 0, Some(word(at + 1)));
        row.fixed_words[0] = 4;
        row.fixed_words[43] = count;
        for (j, bits) in row.fixed_words[11..27].iter_mut().enumerate() {
            *bits = word(at + 2 + j);
        }
        row.values = (0..count as usize).map(|j| word(at + 19 + j)).collect();
        if key & 1 != 0 {
            row.string_bytes = if i == 0 {
                b"abc".to_vec()
            } else {
                b"wxyz".to_vec()
            };
        }
        let source =
            synthetic_component_control(i, vec![row.clone()], PreparedControlEffectSection::Absent);
        let next = if i == 0 {
            append_effective_control_device(&mut devices, 0, key, i, 0, &source, &row, &mut reader)
        } else {
            apply_effective_control_override(
                &mut devices[0],
                None,
                &row,
                i,
                0,
                &source,
                &mut reader,
            )
        }
        .unwrap();
        let device = &devices[0];
        assert_eq!(device.descriptor, row);
        assert_eq!(device.factory_provenance.unit_component_index, 0);
        assert_eq!(
            device.record_text.as_deref(),
            (word(1) & 1 != 0).then_some(b"abc\0".as_slice())
        );
        assert_eq!(*reader.stack, original);
        let clock = device.timeline_schedule.clock;
        let mut dst = snapshot.chunks_exact_mut(4);
        let mut put = |value: u32| dst.next().unwrap().copy_from_slice(&value.to_le_bytes());
        for word in [
            next as u32,
            device.key,
            device.native_word_50_bits.unwrap(),
            clock.start_ms,
            clock.end_ms,
            clock.inverse_ms,
            u32::from(device.timeline_schedule.ready),
            1 + device.descriptor_provenance.unit_component_index as u32,
            device.timeline_tracks.capacity() as u32,
            device.timeline_tracks.len() as u32,
        ] {
            put(word);
        }
        for word in device.coefficient_bits.unwrap() {
            put(word);
        }
        for track in &device.timeline_tracks {
            for word in [
                track.binding,
                track.current,
                track.previous,
                track.target,
                u32::from(track.wrap),
            ] {
                put(word);
            }
        }
    }
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let mut runner = std::process::Command::new(
        std::env::var_os("FPARKAN_CONTROL_DEVICE_TRACKS_ORACLE").expect("x86 device track oracle"),
    );
    runner.arg(std::env::var_os("FPARKAN_CONTROL_DLL").expect("Control.dll"));
    crate::oracle::standalone_results(runner, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires the SHA-checked GOG Control.dll and x86 control_device_tracks.exe"]
fn record_install_and_into_match_physical_snapshots() {
    let edges = prop_oneof![2 => any::<u32>(), 1 => proptest::sample::select(vec![0,1,2,7,0x8000_0000,u32::MAX-1,u32::MAX])];
    let block = (
        edges.clone(),
        prop_oneof![2 => any::<u32>(), 1 => proptest::sample::select(vec![0,0x100,0x200,u32::MAX])],
        any::<[u32; 16]>(),
        proptest::collection::vec(edges.clone(), 0..=6),
    );
    crate::property::compare(
        "Control.dll RVA 0x21d50 + 0x2d890",
        crate::property::seed(0x21d50),
        1024,
        (edges, block.clone(), block),
        encode,
        native,
        execute,
    );
}
