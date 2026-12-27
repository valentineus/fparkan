//! Replay the physical shield receiver in AutoDemo's second class-4 owner.
//! Other devices and scene events are outside this capture.

use super::*;
use crate::{
    append_effective_control_device, apply_effective_control_override,
    control::timeline::isolated_reader, create, load_gameplay_mission, EngineServices,
    MissionControlDeviceTableStatus, MissionMode, MissionRequest, MissionStartupInput,
    OriginalObjectId,
};
use fparkan_vfs::DirectoryVfs;
use fparkan_x87::X87Stack;
use std::{collections::VecDeque, sync::Arc};

pub(in crate::control) struct Trace<'a> {
    rows: VecDeque<(&'a str, Vec<u32>)>,
    manager: u32,
    queries: usize,
}

impl Trace<'_> {
    pub(in crate::control) fn take(&mut self, tag: &str) -> Vec<u32> {
        let (name, data) = self.rows.pop_front().expect("extra call");
        assert_eq!(name, tag);
        data
    }

    fn creation(&self) -> &[u32] {
        let (name, data) = self.rows.front().expect("missing creation");
        assert_eq!(*name, "create");
        data
    }
}

impl<'a> Trace<'a> {
    pub(in crate::control) fn new(input: &'a str) -> Self {
        let rows: VecDeque<(&str, Vec<u32>)> = input
            .lines()
            .map(|line| {
                let mut fields = line.split('\t');
                (
                    fields.next().unwrap(),
                    fields
                        .map(|s| u32::from_str_radix(s, 16).unwrap())
                        .collect(),
                )
            })
            .collect();
        Self {
            manager: rows[2].1[0],
            rows,
            queries: 0,
        }
    }

    pub(in crate::control) fn check_complete(&self) {
        assert_eq!(self.queries, 5);
        assert!(self.rows.is_empty());
    }
}

pub(in crate::control) fn check_names(actual: &[[u8; 32]; 2], expected: &[u32]) {
    let raw: Vec<u8> = expected
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .collect();
    assert_eq!(actual.as_flattened(), raw);
}

impl Tag9EffectsHost for Trace<'_> {
    type Manager = u32;
    type Resource = u32;
    type SceneHandler = u32;
    type Error = MshError;

    fn delete_effect(&mut self, manager: u32, id: u32) -> Result<(), MshError> {
        assert_eq!(self.take("delete"), [manager, id]);
        Ok(())
    }

    fn find_effect(
        &mut self,
        manager: u32,
        first: &[u8; 32],
        second: &[u8; 32],
    ) -> Result<u32, MshError> {
        let row = self.take("find");
        assert_eq!(manager, row[0]);
        check_names(&[*first, *second], &row[1..]);
        Ok(self.creation()[1])
    }

    fn scene_handler(&mut self) -> Result<u32, MshError> {
        Ok(self.creation()[2])
    }

    fn create_effect(
        &mut self,
        manager: u32,
        resource: u32,
        context: Tag9EffectContext<u32>,
        id: u32,
    ) -> Result<(), MshError> {
        assert_eq!(
            self.take("create"),
            [
                manager,
                resource,
                context.scene_handler,
                context.reserved,
                id
            ]
        );
        Ok(())
    }
}

impl AttachmentDevicesHost for Trace<'_> {
    fn current_scene_kind(&mut self) -> Result<u32, MshError> {
        panic!("unexpected scene query on tag 9")
    }

    fn owner_effect_manager(&mut self) -> Result<Option<u32>, MshError> {
        self.queries += 1;
        Ok(Some(self.manager))
    }
}

#[test]
#[ignore = "requires GOG AutoDemo and control_tag9_live.py output"]
fn shield_into_rebinds_the_current_manager_in_record_order() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT").unwrap();
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
    load_gameplay_mission(
        &mut engine,
        MissionRequest {
            key: "MISSIONS/Autodemo.00/data.tma".into(),
            mode: MissionMode::AutoDemo,
        },
        MissionStartupInput {
            queue_time_ms: 0,
            research_creation_gate: false,
        },
        None,
    )
    .unwrap();
    let mission = engine.loaded.as_ref().unwrap();
    let (object, table) = mission
        .control_device_tables
        .iter()
        .enumerate()
        .find(|(_, t)| t.original_id == Some(OriginalObjectId(1)))
        .unwrap();
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        panic!("shield owner table unavailable: {:?}", table.status);
    };
    let current = devices.iter().find(|d| d.factory_tag == 9).unwrap();
    let controls = &mission.mission_assets.object_component_controls[object];
    let factory = &current.factory_provenance;
    let into = &current.descriptor_provenance;
    assert_ne!(factory.unit_component_index, into.unit_component_index);
    let root = controls[factory.unit_component_index].as_ref().unwrap();
    let descriptor = &root.typed_records[factory.typed_record_index];
    let replacement = controls[into.unit_component_index].as_ref().unwrap();
    let changed = &replacement.typed_records[into.typed_record_index];

    let path = std::env::var_os("FPARKAN_CONTROL_TAG9_REPLAY").unwrap();
    let input = std::fs::read_to_string(path).unwrap();
    let mut trace = Trace::new(&input);
    let original = trace.take("initial");
    let initial = new_tag9_attachment_25460();
    assert_eq!(initial.effects.instance_ids, original[..3]);
    check_names(&initial.effects.names, &original[4..]);
    assert_eq!(descriptor.fixed_words[27..43], trace.take("first"));
    let mut stack = X87Stack::EMPTY;
    let mut reader = isolated_reader(&mut stack);
    let mut physical = Vec::new();
    append_effective_control_device(
        &mut physical,
        current.component_id,
        current.key,
        factory.unit_component_index,
        factory.typed_record_index,
        root,
        descriptor,
        &mut reader,
    )
    .unwrap();
    // +0x2dc20 refreshes the same physical device four times before this INTO.
    for _ in 0..4 {
        attach_devices_2dc20(&mut physical, &mut trace).unwrap();
    }
    let before = trace.take("before");
    let previous = &physical[0]
        .class9_effect_attachment
        .as_ref()
        .unwrap()
        .effects;
    assert_eq!(previous.instance_ids, before[..3]);
    check_names(&previous.names, &before[4..]);
    assert_eq!(changed.fixed_words[27..43], trace.take("second"));
    apply_effective_control_override(
        &mut physical[0],
        Some(&mut trace),
        changed,
        into.unit_component_index,
        into.typed_record_index,
        replacement,
        &mut reader,
    )
    .unwrap();
    let after = trace.take("after");
    let actual = physical[0].class9_effect_attachment.as_ref().unwrap();
    trace.check_complete();
    assert_eq!(actual.effects.manager, Some(after[0]));
    assert_eq!(actual.flags, after[1]);
    assert_eq!(actual.effects.instance_ids, after[2..5]);
    check_names(&actual.effects.names, &after[6..]);
    assert_eq!(
        actual.effects.names,
        current
            .class9_effect_attachment
            .as_ref()
            .unwrap()
            .effects
            .names
    );
}
