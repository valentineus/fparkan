use super::*;

pub(in crate::control) mod live;
use crate::tests::synthetic_effective_control_device;
use fparkan_msh::agent_kind;
use fparkan_x87::control::pose::activation_devices::tag9::Tag9EffectContext;

struct Owner {
    calls: Vec<&'static str>,
    manager: Option<u32>,
    scene_kind: u32,
}

impl Tag9EffectsHost for Owner {
    type Manager = u32;
    type Resource = u32;
    type SceneHandler = u32;
    type Error = MshError;

    fn delete_effect(&mut self, _: u32, _: u32) -> Result<(), MshError> {
        panic!("an empty resource pair does not delete effects")
    }

    fn find_effect(&mut self, _: u32, _: &[u8; 32], _: &[u8; 32]) -> Result<u32, MshError> {
        panic!("an empty resource pair does not resolve effects")
    }

    fn scene_handler(&mut self) -> Result<u32, MshError> {
        panic!("an empty resource pair does not query the scene handler")
    }

    fn create_effect(
        &mut self,
        _: u32,
        _: u32,
        _: Tag9EffectContext<u32>,
        _: u32,
    ) -> Result<(), MshError> {
        panic!("an empty resource pair does not instantiate effects")
    }
}

impl AttachmentDevicesHost for Owner {
    fn current_scene_kind(&mut self) -> Result<u32, MshError> {
        self.calls.push("scene kind");
        Ok(self.scene_kind)
    }

    fn owner_effect_manager(&mut self) -> Result<Option<u32>, MshError> {
        self.calls.push("effect manager");
        Ok(self.manager)
    }
}

fn record(factory: u32, descriptor: u32) -> EffectiveControlDevice {
    synthetic_effective_control_device(factory, descriptor, 0, None, None)
}

#[test]
fn tag15_attachment_reads_the_current_full_scene_kind() {
    // A scene byte image exercises the verified AniMesh getter. The adapter's
    // caller supplies the actual current scene receiver during attachment.
    let mut scene = [0; 0x6dc];
    let mut device = synthetic_effective_control_device(15, 10, 0, None, None);
    for (kind, expected) in [(0x8000_0003_u32, 0), (4, 0), (3, 1), (4, 1)] {
        scene[0x6d8..].copy_from_slice(&kind.to_le_bytes());
        let mut queries = 0;
        attach_tag15_22b00(&mut device, || {
            queries += 1;
            agent_kind(&scene)
        })
        .unwrap();
        assert_eq!(queries, 1);
        assert_eq!(device.native_byte_94, Some(expected));
    }
}

#[test]
fn tag15_propagates_an_unavailable_scene_without_changing_its_latch() {
    let mut device = synthetic_effective_control_device(15, 15, 0, None, None);
    device.native_byte_94 = Some(0xb7);
    assert!(attach_tag15_22b00(&mut device, || agent_kind(&[])).is_err());
    assert_eq!(device.native_byte_94, Some(0xb7));
}

#[test]
fn auto_demo_root_uses_physical_order_and_preserves_ret_devices() {
    let mut devices = vec![
        record(5, 9),
        record(19, 15),
        record(9, 17),
        record(10, 9),
        record(15, 2),
        record(27, 4),
    ];
    let original = devices.clone();
    let mut owner = Owner {
        calls: Vec::new(),
        manager: Some(0x450),
        scene_kind: 4,
    };
    attach_devices_2dc20(&mut devices, &mut owner).unwrap();
    assert_eq!(owner.calls, ["effect manager", "scene kind"]);
    for index in [0, 1, 3, 4, 5] {
        assert_eq!(devices[index], original[index]);
    }
    let effects = &devices[2]
        .class9_effect_attachment
        .as_deref()
        .unwrap()
        .effects;
    assert_eq!(effects.manager, Some(0x450));
    assert_eq!(effects.instance_ids, [u32::MAX; 3]);
    assert_eq!(effects.names, [[0; 32]; 2]);

    owner.calls.clear();
    owner.manager = None;
    owner.scene_kind = 3;
    attach_devices_2dc20(&mut devices, &mut owner).unwrap();
    assert_eq!(owner.calls, ["effect manager", "scene kind"]);
    assert_eq!(
        devices[2]
            .class9_effect_attachment
            .as_ref()
            .unwrap()
            .effects
            .manager,
        None
    );
    assert_eq!(devices[4].native_byte_94, Some(1));
}

#[test]
fn fallback_factory_refresh_preserves_the_device_and_continues() {
    for tag in [34, 0, 31, u32::MAX] {
        let mut devices = vec![record(tag, tag), record(15, 15)];
        let fallback = devices[0].clone();
        let mut owner = Owner {
            calls: Vec::new(),
            manager: Some(0x450),
            scene_kind: 3,
        };
        attach_devices_2dc20(&mut devices, &mut owner).unwrap();
        assert_eq!(devices[0], fallback);
        assert_eq!(devices[1].native_byte_94, Some(1));
        assert_eq!(owner.calls, ["scene kind"]);
    }
}

#[test]
fn absent_projectile_callback_reports_its_rva_after_earlier_devices() {
    let mut devices = vec![record(15, 15), record(2, 2), record(9, 9)];
    let mut owner = Owner {
        calls: Vec::new(),
        manager: Some(0x450),
        scene_kind: 3,
    };
    let result = attach_devices_2dc20(&mut devices, &mut owner);
    assert!(result.unwrap_err().to_string().contains("0x296f0"));
    assert_eq!(owner.calls, ["scene kind"]);
    assert_eq!(devices[0].native_byte_94, Some(1));
    assert_eq!(
        devices[2]
            .class9_effect_attachment
            .as_ref()
            .unwrap()
            .effects
            .manager,
        None
    );
}

fn put_pair(descriptor: &mut fparkan_assets::PreparedControlTypedRecord, pair: [[u8; 32]; 2]) {
    for (word, bytes) in descriptor.fixed_words[27..43]
        .iter_mut()
        .zip(pair.as_flattened().chunks_exact(4))
    {
        *word = u32::from_le_bytes(bytes.try_into().unwrap());
    }
}

#[test]
fn tag9_record_reader_uses_physical_name_setter_before_owner_binding() {
    use crate::control::timeline::{isolated_reader, RecordTarget};
    use fparkan_x87::X87Stack;

    let mut device = record(9, 9);
    let mut descriptor = device.descriptor.clone();
    let mut pair = [[0; 32]; 2];
    pair[0][..7].copy_from_slice(b"FX.RLB\0");
    pair[1][..7].copy_from_slice(b"SHIELD\0");
    put_pair(&mut descriptor, pair);
    descriptor.string_bytes = b"other text".to_vec();
    let mut stack = X87Stack::EMPTY;
    let mut reader = isolated_reader(&mut stack);
    reader
        .read_21d50(&mut device, &descriptor, RecordTarget::New)
        .unwrap();
    let attachment = device.class9_effect_attachment.as_ref().unwrap();
    assert_eq!(attachment.effects.names, pair);
    assert_eq!(attachment.effects.manager, None);
    assert_eq!(attachment.flags, 0x0040_0000);
    assert_eq!(
        device.record_text.as_deref(),
        Some(b"other text\0".as_slice())
    );

    pair[1].make_ascii_lowercase();
    put_pair(&mut descriptor, pair);
    reader
        .read_21d50(&mut device, &descriptor, RecordTarget::Override(None))
        .unwrap();
    assert_eq!(
        &device
            .class9_effect_attachment
            .as_ref()
            .unwrap()
            .effects
            .names[1][..7],
        b"SHIELD\0"
    );

    pair[1][0] = b'x';
    put_pair(&mut descriptor, pair);
    reader
        .read_21d50(&mut device, &descriptor, RecordTarget::Override(None))
        .unwrap();
    let projected = device.class9_effect_attachment.as_ref().unwrap();
    assert_eq!(projected.effects.names[1], pair[1]);
    assert_eq!(projected.effects.instance_ids, [u32::MAX; 3]);
    assert_eq!(projected.effects.manager, None);
}
