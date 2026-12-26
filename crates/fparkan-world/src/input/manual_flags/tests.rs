use super::*;
use std::convert::Infallible;

#[test]
fn native_reader_rows_and_sentinel() {
    let mut rows = [[0; 4]; 0x46];
    let byte_values = [0, 1, 2, 0xff];
    let native_byte_flags = [0, 1, 1, 1];
    for index in 0..rows.len() {
        for (a, first) in byte_values.into_iter().zip(native_byte_flags) {
            for (b, second) in byte_values.into_iter().zip(native_byte_flags) {
                for (c, third) in byte_values.into_iter().zip(native_byte_flags) {
                    rows[index] = [a, b, c, 0xf3];
                    let expected = Some(first + 2 * second + 4 * third);
                    assert_eq!(manual_row_flags_f000(&rows, index as u32), expected);
                    if index == GLOBAL_ROW as usize {
                        assert_eq!(manual_row_flags_f000(&rows, u32::MAX), expected);
                    }
                }
            }
        }
    }
    assert_eq!(manual_row_flags_f000(&rows, 0x46), None);
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Call {
    OwnerPose(u32),
    Tag(u32),
    Metadata(u32),
    Find(u32, u32),
    Kind,
    Mode(u32, u32),
    Pose(u32, [u32; 3]),
}

struct Host {
    tags: [u32; 9],
    metadata: Option<u32>,
    kind: Option<u32>,
    calls: Vec<Call>,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            tags: [2, 24, 2, 18, 2, 24, 2, 24, 24],
            metadata: None,
            kind: None,
            calls: Vec::new(),
        }
    }
}

impl ManualFlagHost for Host {
    type Error = Infallible;

    fn read_owner_pose(
        &mut self,
        _state: &ManualFlagState,
        slot: u32,
        words: &mut [u32; 3],
    ) -> Result<(), Self::Error> {
        assert_eq!(*words, [0; 3]);
        *words = [0x3f80_0000, 0x4000_0000, 0x4040_0000];
        self.calls.push(Call::OwnerPose(slot));
        Ok(())
    }

    fn device_tag(&mut self, _state: &ManualFlagState, row: u32) -> Result<u32, Self::Error> {
        self.calls.push(Call::Tag(row));
        Ok(self.tags[row as usize])
    }

    fn device_metadata_flags(
        &mut self,
        _state: &ManualFlagState,
        row: u32,
    ) -> Result<Option<u32>, Self::Error> {
        self.calls.push(Call::Metadata(row));
        Ok(self.metadata)
    }

    fn find_device(
        &mut self,
        _state: &ManualFlagState,
        start: u32,
        tag: u32,
    ) -> Result<Option<u32>, Self::Error> {
        self.calls.push(Call::Find(start, tag));
        Ok(self
            .tags
            .iter()
            .enumerate()
            .skip(start as usize)
            .find(|&(_, &value)| value == tag)
            .map(|(index, _)| index as u32))
    }

    fn owner_kind(&mut self, _state: &ManualFlagState) -> Result<Option<u32>, Self::Error> {
        self.calls.push(Call::Kind);
        Ok(self.kind)
    }

    fn set_device_mode(
        &mut self,
        _state: &ManualFlagState,
        row: u32,
        mode: u32,
    ) -> Result<(), Self::Error> {
        self.calls.push(Call::Mode(row, mode));
        Ok(())
    }

    fn write_device_pose(
        &mut self,
        _state: &ManualFlagState,
        row: u32,
        value: [u32; 3],
    ) -> Result<(), Self::Error> {
        self.calls.push(Call::Pose(row, value));
        Ok(())
    }
}

fn state() -> ManualFlagState {
    ManualFlagState {
        rows: [[0x80, 0x40, 0x91, 0xda]; 0x46],
        owner_pose_words: [0x5678_1234, 0x7654_3210],
        owner_pose_bytes: [0xc6, 0xb7],
        owner_pose_reference: 0xaed7_c5b3,
        device_pose_pending: 0x9e,
    }
}

#[test]
fn native_sentinel_clears_owner_pose_on_bit_zero() {
    for (flags, row) in [
        (0, [0, 0, 0, 0]),
        (1, [1, 0, 0x91, 0xda]),
        (2, [0, 1, 0x91, 0xda]),
        (3, [1, 1, 0x91, 0xda]),
        (4, [0, 0, 0, 0]),
        (u32::MAX, [1, 1, 0x91, 0xda]),
    ] {
        for index in [u32::MAX, 0x45] {
            let mut owner = state();
            let mut host = Host::default();
            set_manual_row_flags_ed20(&mut owner, index, flags, &mut host).unwrap();
            let mut expected = state();
            expected.rows[0x45] = row;
            if flags & 1 != 0 {
                expected.owner_pose_words = [0; 2];
                expected.owner_pose_bytes = [0; 2];
                expected.owner_pose_reference = 0;
                assert_eq!(host.calls, [Call::OwnerPose(0x10), Call::OwnerPose(0x0c)]);
            } else {
                assert!(host.calls.is_empty());
            }
            assert_eq!(owner, expected);
        }
    }
}

#[test]
fn native_physical_rows_keep_partial_flags_and_dispatch_by_tag() {
    use Call::*;
    for (tag, flags, metadata, row, calls) in [
        (0, 4, None, [0, 0, 0, 0], vec![Tag(0)]),
        (
            1,
            2,
            None,
            [0, 1, 0x91, 0xda],
            vec![
                Tag(0),
                Mode(0, 0x200),
                Pose(0, [0x3f00_0000, 0x3f00_0000, 0]),
            ],
        ),
        (
            2,
            1,
            Some(4),
            [1, 0, 0x91, 0xda],
            vec![Tag(0), Metadata(0), Mode(0, 0)],
        ),
        (
            2,
            3,
            None,
            [1, 1, 1, 0xda],
            vec![Tag(0), Metadata(0), Mode(0, 0)],
        ),
        (4, 2, None, [0, 1, 1, 0xda], vec![Tag(0), Mode(0, 0x200)]),
        (24, 3, None, [1, 1, 0x91, 0xda], vec![Tag(0)]),
    ] {
        let mut owner = state();
        let mut host = Host {
            metadata,
            ..Host::default()
        };
        host.tags[0] = tag;
        set_manual_row_flags_ed20(&mut owner, 0, flags, &mut host).unwrap();
        let mut expected = state();
        expected.rows[0] = row;
        if tag == 1 {
            expected.device_pose_pending = 0;
        }
        assert_eq!(owner, expected, "tag={tag} flags={flags}");
        assert_eq!(host.calls, calls, "tag={tag} flags={flags}");
    }
}

#[test]
fn native_weapon_selection_resolves_pair_before_owner_kind() {
    use Call::*;
    for (metadata, kind, selected, suffix) in [
        (4, None, 1, vec![Mode(5, 0x21), Mode(2, 0)]),
        (0, None, 0x91, vec![Kind, Mode(2, 0)]),
        (0, Some(0), 1, vec![Kind, Mode(5, 0x21), Mode(2, 0)]),
        (
            0,
            Some(HERO_SCENE_KIND),
            0,
            vec![Kind, Mode(5, 0x22), Mode(2, 0)],
        ),
    ] {
        let mut owner = state();
        let mut host = Host {
            metadata: Some(metadata),
            kind,
            ..Host::default()
        };
        set_manual_row_flags_ed20(&mut owner, 2, 3, &mut host).unwrap();
        let mut expected = state();
        expected.rows[2] = [1, 1, selected, 0xda];
        assert_eq!(owner, expected);
        assert_eq!(
            host.calls,
            [
                vec![
                    Tag(2),
                    Metadata(2),
                    Find(0, 2),
                    Find(0, 2),
                    Find(1, 2),
                    Find(0, 24),
                    Find(2, 24)
                ],
                suffix
            ]
            .concat(),
        );
    }
}
