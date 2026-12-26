//! Replay the first attachment on an already assembled real owner.

use super::*;
use fparkan_assets::PreparedControlSupports;
use fparkan_x87::control::pose::{
    activation::ActivationRecord,
    activation_devices::tag9::{Tag9EffectContext, Tag9EffectsHost},
    body_step::BodyStepMotion,
    interpolation::PoseInterpolationState,
    supports::SupportGroup,
    transition::OwnerPhaseState,
};
use std::{iter::Peekable, str::Lines};

pub(crate) mod replay;

mod owner_packet {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tools/oracle/control_body_step_owner.rs"
    ));
}

pub(crate) struct EffectStep {
    pub(crate) resource: u32,
    pub(crate) scene_handler: u32,
    pub(crate) serial: u32,
    pub(crate) create_return: u32,
    pub(crate) lookup_before: [u32; 4],
    pub(crate) lookup_after: [u32; 4],
    pub(crate) scene_fp: [u32; 4],
    pub(crate) create_before: [u32; 4],
    pub(crate) create_after: [u32; 4],
}

pub(crate) struct InitialEffectGroup {
    pub(crate) selection: u32,
    pub(crate) return_eax: u32,
    pub(crate) before: [u32; 4],
    pub(crate) rows: Vec<[u32; 25]>,
}

pub(crate) struct RecordedAttachmentState {
    pub(crate) clock: BodyClock,
    pub(crate) body: BodyStepState,
    pub(crate) scale: ActivationScale,
    pub(crate) history: ActivationHistory<ActiveSupportContacts>,
    pub(crate) support: SupportState,
}

impl RecordedAttachmentState {
    pub(crate) fn borrow(&mut self) -> BodyAttachmentState<'_> {
        BodyAttachmentState {
            clock: &mut self.clock,
            body: &mut self.body,
            scale: &mut self.scale,
            history: &mut self.history,
            support: &mut self.support,
        }
    }
}

pub(crate) struct FirstAttachment {
    pub(crate) game_time: NonZeroU32,
    pub(crate) scene_world: [u32; 16],
    pub(crate) scratch: SupportScratch,
    pub(crate) reference_padding: [u8; 2],
    pub(crate) effects: Vec<EffectStep>,
    pub(crate) initial_effect_group: Option<InitialEffectGroup>,
    recorded_owner: Option<([u32; 169], [u32; 14])>,
    initial_clock: [u32; 9],
    end_clock: [u32; 9],
    active: [u32; 39],
    initial_scale: [u32; 10],
    end_scale: [u32; 10],
    initial_mesh_world: [u32; 16],
    initial_mesh_phase: [u32; 8],
    effect_names: [[u8; 32]; 2],
    manager_present: bool,
    effect_ids: [u32; 3],
    scene_kind: u32,
    latch: [u32; 2],
    providers: Vec<[u32; 4]>,
    devices: Vec<[u32; 7]>,
    pub(crate) initial_fp: [u32; 4],
    pub(crate) matrix_fp: [u32; 4],
    support_input_fp: [u32; 4],
    final_fp: [u32; 4],
    references: [u32; 46],
    final_flags: [u32; 5],
}

struct Packet<'a>(Peekable<Lines<'a>>);

impl Packet<'_> {
    fn row<const N: usize>(&mut self, label: &str) -> [u32; N] {
        let mut words = self.0.next().expect(label).split_ascii_whitespace();
        assert_eq!(words.next(), Some(label));
        let values = std::array::from_fn(|_| {
            u32::from_str_radix(words.next().expect(label), 16).expect(label)
        });
        assert!(words.next().is_none(), "extra data at {label}");
        values
    }

    fn rows<const N: usize>(&mut self, label: &str) -> Vec<[u32; N]> {
        let mut rows = Vec::new();
        while self
            .0
            .peek()
            .and_then(|line| line.split_ascii_whitespace().next())
            == Some(label)
        {
            rows.push(self.row(label));
        }
        rows
    }
}

impl FirstAttachment {
    pub(crate) fn parse(text: &str) -> Self {
        let mut packet = Packet(text.lines().peekable());
        let [stamp, adjusted] = packet.row("STAMP");
        let initial_clock = packet.row("CLOCK_IN");
        let copied_clock: [u32; 9] = packet.row("CLOCK_COPY");
        assert_eq!(copied_clock[3], adjusted);
        let _: [u32; 3] = packet.row("MATRIX_META");
        let scene_world = packet.row("MATRIX");
        let active = packet.row("ACTIVE");
        let initial_mesh_world = packet.row("MESH_WORLD_IN");
        let _: [u32; 16] = packet.row("MESH_WORLD_COPY");
        let initial_mesh_phase = packet.row("MESH_PHASE_IN");
        let _: [u32; 8] = packet.row("MESH_PHASE_COPY");
        let [previous_manager, manager, a, b, c] = packet.row("EFFECT_MANAGER");
        assert_eq!(previous_manager, 0);
        let names: [u32; 16] = packet.row("EFFECT_NAMES");
        let effect_names = std::array::from_fn(|pair| {
            std::array::from_fn(|byte| names[pair * 8 + byte / 4].to_le_bytes()[byte % 4])
        });
        let [scene_kind, old_latch, updated_latch] = packet.row("KIND");
        let initial_scale = packet.row("SCALE_IN");
        let end_scale = packet.row("SCALE_COPY");
        let scratch: [u32; 8] = packet.row("SCRATCH");
        let references: [u32; 46] = packet.row("REFERENCES");
        assert_eq!(references[22] >> 24, scratch[7]);
        let providers = packet.rows("PROVIDER");
        let devices = packet.rows("DEVICE_CLOCK");
        let initial_fp = packet.row("FP_IN");
        let matrix_fp = packet.row("FP_MATRIX");
        let _: [u32; 4] = packet.row("FP_EFFECTS");
        let _: [u32; 4] = packet.row("FP_KIND");
        let support_input_fp = packet.row("FP_COPIED");
        let _: [u32; 5] = packet.row("FLAGS_COPIED");
        let _: [u32; 4] = packet.row("FP_SCRATCH");
        let _: [u32; 4] = packet.row("FP_SUPPORT_POST");
        let _: [u32; 5] = packet.row("FLAGS_SUPPORT_POST");
        let _: [u32; 9] = packet.row("CLOCK_SUPPORT_POST");
        let _: [u32; 4] = packet.row("FP_KEY_POST");
        let _: [u32; 5] = packet.row("FLAGS_KEY_POST");
        let _: [u32; 9] = packet.row("CLOCK_KEY_POST");
        let final_fp = packet.row("FP_EFFECT_POST");
        let final_flags = packet.row("FLAGS_EFFECT_POST");
        let end_clock = packet.row("CLOCK_EFFECT_POST");
        let mut effects = Vec::new();
        let mut initial_effect_group = None;
        let recorded_owner = packet.0.peek().map(|_| ()).map(|()| {
            let owner = packet.row("INITIAL_OWNER");
            let support = packet.row("INITIAL_SUPPORT");
            effects = packet
                .rows::<24>("FX_STEP")
                .into_iter()
                .map(|row| EffectStep {
                    resource: row[0],
                    scene_handler: row[1],
                    serial: row[2],
                    create_return: row[3],
                    lookup_before: row[4..8].try_into().unwrap(),
                    lookup_after: row[8..12].try_into().unwrap(),
                    scene_fp: row[12..16].try_into().unwrap(),
                    create_before: row[16..20].try_into().unwrap(),
                    create_after: row[20..24].try_into().unwrap(),
                })
                .collect();
            let [selection, count, return_eax, cw, sw, tw, mxcsr] = packet.row("INITIAL_FX");
            let rows = packet.rows("INITIAL_FX_ROW");
            assert_eq!(rows.len(), count as usize);
            initial_effect_group = Some(InitialEffectGroup {
                selection,
                return_eax,
                before: [cw, sw, tw, mxcsr],
                rows,
            });
            (owner, support)
        });
        assert!(packet.0.next().is_none());
        Self {
            game_time: NonZeroU32::new(stamp).unwrap(),
            scene_world,
            scratch: SupportScratch {
                retained: scratch[..6].try_into().unwrap(),
                tail: scratch[6],
            },
            reference_padding: [scratch[7] as u8, (references[45] >> 24) as u8],
            effects,
            initial_effect_group,
            recorded_owner,
            initial_clock,
            end_clock,
            active,
            initial_scale,
            end_scale,
            initial_mesh_world,
            initial_mesh_phase,
            effect_names,
            manager_present: manager != 0,
            effect_ids: [a, b, c],
            scene_kind,
            latch: [old_latch, updated_latch],
            providers,
            devices,
            initial_fp,
            matrix_fp,
            support_input_fp,
            final_fp,
            references,
            final_flags,
        }
    }

    /// Decode the measured pre-attachment owner fields. The authored CTLD
    /// still supplies the physical state and contact rows through 0x8b10.
    pub(crate) fn initial_state(
        &self,
        authored: &PreparedControlSupports,
    ) -> Result<RecordedAttachmentState, MshError> {
        let (owner, initial_support) = self.recorded_owner.as_ref().ok_or_else(|| {
            MshError::InvalidGeometry(
                "Control.dll RVA 0x31868: initial owner fields were not captured".into(),
            )
        })?;
        let mut raw = [0; owner_packet::OWNER_BYTES];
        // Only the recorded ranges are copied. read_owner reads exactly
        // these fields from this test packet, with no native pointer reads.
        for (offset, values) in [
            (0x50, &owner[0..1]),
            (0x618, &owner[2..3]),
            (0x65c, &owner[3..4]),
            (0xd0, &owner[4..16]),
            (0x100, &owner[16..]),
        ] {
            for (destination, value) in raw[offset..offset + values.len() * 4]
                .chunks_exact_mut(4)
                .zip(values)
            {
                destination.copy_from_slice(&value.to_le_bytes());
            }
        }
        let body = owner_packet::read_owner(&raw, true, owner[1] == 0);
        let clock = BodyClock {
            enabled: self.initial_clock[2] as u8,
            now: self.initial_clock[3],
            elapsed: self.initial_clock[4],
            baseline: self.initial_clock[5],
        };
        assert_eq!(clocks(&clock, &body), self.initial_clock);
        let scale = ActivationScale {
            scale: self.initial_scale[..3].try_into().unwrap(),
            product: self.initial_scale[3],
            metrics: self.initial_scale[4..7].try_into().unwrap(),
        };
        assert_eq!(initial_support[11..], [0, 0, 0]);
        let mut support = SupportState {
            default_key: initial_support[3..8].try_into().unwrap(),
            contact_count: 0,
            group_count: 0,
            physical_group_count: 0,
            groups: Vec::new(),
            fallback: SupportGroup::fallback_01220(),
            references: Vec::new(),
            reference_count: 0,
            reference_capacity: 0,
            scale: scale.scale,
        };
        super::super::load_support_groups_8b10(&mut support, authored);
        let history = ActivationHistory {
            state_index: owner_packet::word(&raw, 0xfc),
            backing: None,
            length: 0,
            capacity: 0,
            physical_count: support.physical_group_count,
            current: ActivationRecord {
                words: owner_packet::words(&raw, 0x100),
                contacts: ActiveSupportContacts::Raw(owner_packet::word(&raw, 0x19c)),
            },
        };
        Ok(RecordedAttachmentState {
            clock,
            body,
            scale,
            history,
            support,
        })
    }

    /// Drive the same attachment used by runtime against the physical owner.
    /// The caller supplies the real or separately replayed external calls. If
    /// a callback is unavailable, execution stops at its own error boundary.
    pub(crate) fn run<H: BodyAttachmentHost>(
        &self,
        owner: &mut OwnerMesh,
        state: BodyAttachmentState<'_>,
        tables: BodyAttachmentTables<'_>,
        host: &mut H,
    ) -> Result<(), MshError> {
        check_stack(host.stack(), self.initial_fp);
        assert_eq!(clocks(state.clock, state.body), self.initial_clock);
        assert_eq!(scales(state.scale, owner), self.initial_scale);
        {
            let mesh = owner.pose.view();
            assert_eq!(*mesh.root_world, self.initial_mesh_world);
            let [[a, b], [c, d]] = mesh.interpolation.phase_words;
            assert_eq!(
                [
                    a,
                    b,
                    c,
                    d,
                    mesh.interpolation.alpha,
                    mesh.interpolation.weight
                ],
                self.initial_mesh_phase[..6]
            );
        }
        assert_eq!(tables.providers.len(), self.providers.len());
        for (row, value) in tables.providers.iter().zip(&self.providers) {
            assert_eq!(
                [row.current_amount_bits, row.processed_amount_bits],
                value[..2]
            );
        }
        assert_eq!(tables.devices.len(), self.devices.len());
        for (device, captured) in tables.devices.iter().zip(&self.devices) {
            assert_eq!(device_clock(device), captured[..4]);
        }
        let tag9 = tables
            .devices
            .iter()
            .find(|device| device.factory_tag == 9)
            .unwrap();
        let effects = &tag9.class9_effect_attachment.as_ref().unwrap().effects;
        assert_eq!(effects.names, self.effect_names);
        assert_eq!(effects.instance_ids, self.effect_ids);
        let tag15 = tables
            .devices
            .iter()
            .find(|device| device.factory_tag == 15)
            .unwrap();
        assert_eq!(u32::from(tag15.native_byte_94.unwrap()), self.latch[0]);

        let support = &mut *state.support;
        let body = &mut *state.body;
        let clock = &mut *state.clock;
        let history = &mut *state.history;
        let scale = &mut *state.scale;
        let devices = &mut *tables.devices;
        let providers = &mut *tables.providers;
        let mut observed = Observed {
            first: self,
            inner: host,
            effect_manager: None,
        };
        attach_body_31868(
            owner,
            BodyAttachmentState {
                clock,
                body,
                history,
                scale,
                support,
            },
            BodyAttachmentTables {
                devices,
                providers,
                ..tables
            },
            self.game_time,
            &mut observed,
        )?;
        assert_eq!(body.phase.pose.prior, self.scene_world);
        assert_eq!(body.phase.pose.base, self.scene_world);
        assert_eq!(body.phase.pose.published, self.scene_world);
        assert_eq!(clocks(clock, body), self.end_clock);
        assert_eq!(scales(scale, owner), self.end_scale);
        assert_eq!(history.current.words, self.active);
        assert_eq!(history.current.contacts, ActiveSupportContacts::Group(0));
        assert_eq!(history.length, 1);
        assert_eq!(history.capacity, 8);
        assert_eq!(history.backing.as_ref().unwrap()[0], 0);
        assert_eq!(support.reference_count, 2);
        for (reference, expected) in support.references[..2]
            .iter()
            .zip(self.references.chunks_exact(23))
        {
            assert_eq!(reference.words, expected);
        }
        for (row, captured) in providers.iter().zip(&self.providers) {
            assert_eq!(
                [row.current_amount_bits, row.processed_amount_bits],
                captured[2..]
            );
        }
        for (device, captured) in devices.iter().zip(&self.devices) {
            assert_eq!(device_clock(device)[1..], captured[4..]);
        }
        let attached_manager = devices
            .iter()
            .find(|device| device.factory_tag == 9)
            .unwrap()
            .class9_effect_attachment
            .as_ref()
            .unwrap()
            .effects
            .manager;
        assert_eq!(
            Some(attached_manager),
            observed.effect_manager,
            "tag 9 must retain the manager returned by the owner"
        );
        let tag15 = devices
            .iter()
            .find(|device| device.factory_tag == 15)
            .unwrap();
        assert_eq!(u32::from(tag15.native_byte_94.unwrap()), self.latch[1]);
        let mesh = owner.pose.view();
        assert_eq!(mesh.caches.len(), self.final_flags[0] as usize);
        for (node, expected) in [5, 12]
            .into_iter()
            .zip(self.final_flags[1..].chunks_exact(2))
        {
            let properties = &mesh.properties[node];
            assert_eq!(u32::from(mesh.caches[node].flags), expected[0]);
            assert_eq!(
                [
                    mesh.caches[node].valid,
                    properties.hidden,
                    properties.own_phases,
                    properties.world_rotation
                ],
                expected[1].to_le_bytes(),
            );
        }
        Ok(())
    }
}

#[test]
#[ignore = "requires a local first-attachment packet from control_first_attachment_live.py"]
fn captured_first_attachment_reads_physical_device_and_scratch_inputs() {
    let path = std::env::var_os("FPARKAN_CONTROL_FIRST_ATTACHMENT_REPLAY")
        .expect("path to the first-attachment packet");
    let first = FirstAttachment::parse(&std::fs::read_to_string(path).unwrap());
    assert_eq!(first.active[1], 0x850c7);
    assert_eq!(
        first.devices.iter().map(|row| row[0]).collect::<Vec<_>>(),
        [5, 19, 9, 10, 15, 27]
    );
    assert!(first.manager_present);
    assert!(first
        .effect_names
        .iter()
        .all(|name| name[0] != 0 && name.contains(&0)));
    assert_eq!(first.effect_ids, [u32::MAX; 3]);
    assert_eq!(first.scratch.retained.as_slice(), &first.references[10..16]);
    assert_eq!(first.scratch.tail, first.references[21]);
}

fn check_stack(stack: &X87Stack, fp: [u32; 4]) {
    assert_eq!(fp[0], 0x007f);
    assert_eq!(
        fp[2], 0xffff,
        "live ST payloads require a raw register capture"
    );
    assert_eq!([u32::from(stack.status), u32::from(stack.tags)], fp[1..3]);
}

fn clocks(clock: &BodyClock, body: &BodyStepState) -> [u32; 9] {
    [
        body.phase.start,
        body.clock,
        u32::from(clock.enabled),
        clock.now,
        clock.elapsed,
        clock.baseline,
        body.phase.duration,
        body.phase.old_weight,
        body.phase.new_weight,
    ]
}

fn scales(scale: &ActivationScale, owner: &OwnerMesh) -> [u32; 10] {
    let [a, b, c] = scale.scale;
    let [d, e, f] = scale.metrics;
    let [x, y, z] = owner.pose().scale_words().1;
    [a, b, c, scale.product, d, e, f, x, y, z]
}

fn device_clock(device: &EffectiveControlDevice) -> [u32; 4] {
    let clock = device.timeline_schedule.clock;
    [
        device.factory_tag,
        clock.start_ms,
        clock.end_ms,
        clock.inverse_ms,
    ]
}

struct Observed<'a, H> {
    first: &'a FirstAttachment,
    inner: &'a mut H,
    effect_manager: Option<Option<u32>>,
}

impl<H: BodyAttachmentHost> Tag9EffectsHost for Observed<'_, H> {
    type Manager = u32;
    type Resource = H::Resource;
    type SceneHandler = H::SceneHandler;
    type Error = MshError;

    fn delete_effect(&mut self, manager: u32, id: u32) -> Result<(), MshError> {
        self.inner.delete_effect(manager, id)
    }

    fn find_effect(
        &mut self,
        manager: u32,
        archive: &[u8; 32],
        name: &[u8; 32],
    ) -> Result<Self::Resource, MshError> {
        self.inner.find_effect(manager, archive, name)
    }

    fn scene_handler(&mut self) -> Result<Self::SceneHandler, MshError> {
        self.inner.scene_handler()
    }

    fn create_effect(
        &mut self,
        manager: u32,
        resource: Self::Resource,
        context: Tag9EffectContext<Self::SceneHandler>,
        id: u32,
    ) -> Result<(), MshError> {
        self.inner.create_effect(manager, resource, context, id)
    }
}

impl<H: BodyAttachmentHost> ActivationAllocator for Observed<'_, H> {
    type Error = MshError;

    fn allocate_entries(&mut self, capacity: u32) -> Result<Option<Vec<u32>>, MshError> {
        self.inner.allocate_entries(capacity)
    }

    fn release_entries(&mut self, backing: Vec<u32>) {
        self.inner.release_entries(backing);
    }
}

impl<H: BodyAttachmentHost> AttachmentDevicesHost for Observed<'_, H> {
    fn current_scene_kind(&mut self) -> Result<u32, MshError> {
        let kind = self.inner.current_scene_kind()?;
        assert_eq!(kind, self.first.scene_kind);
        Ok(kind)
    }

    fn owner_effect_manager(&mut self) -> Result<Option<u32>, MshError> {
        let manager = self.inner.owner_effect_manager()?;
        assert_eq!(manager.is_some(), self.first.manager_present);
        assert!(self.effect_manager.replace(manager).is_none());
        Ok(manager)
    }

    fn refresh_device(
        &mut self,
        devices: &mut Vec<EffectiveControlDevice>,
        index: usize,
        rva: u32,
    ) -> Result<(), MshError> {
        self.inner.refresh_device(devices, index, rva)
    }
}

impl<H: BodyAttachmentHost> BodyAttachmentHost for Observed<'_, H> {
    fn stack(&mut self) -> &mut X87Stack {
        self.inner.stack()
    }

    fn scene_world_2470(&mut self) -> Result<&[u32; 16], MshError> {
        // The armed capture stopped after selector 2. The underlying scene
        // host still runs its query, with the one owner scene allocation.
        let matrix = self.inner.scene_world_2470()?;
        assert_eq!(*matrix, self.first.scene_world);
        Ok(matrix)
    }

    fn support_io_19df0(&mut self) -> Result<AttachmentSupportIo<'_>, MshError> {
        let mut io = self.inner.support_io_19df0()?;
        check_stack(io.arithmetic.stack, self.first.support_input_fp);
        assert_eq!(*io.arithmetic.mxcsr, self.first.support_input_fp[3]);
        io.scratch = self.first.scratch;
        Ok(io)
    }

    fn play_initial_effects_2800(
        &mut self,
        mesh: &mut OwnerMesh,
        devices: &mut [EffectiveControlDevice],
    ) -> Result<(), MshError> {
        self.inner.play_initial_effects_2800(mesh, devices)?;
        check_stack(self.inner.stack(), self.first.final_fp);
        Ok(())
    }

    fn align_body_18800(
        &mut self,
        mesh: &mut OwnerMesh,
        body: &mut BodyStepState,
    ) -> Result<(), MshError> {
        self.inner.align_body_18800(mesh, body)
    }

    fn publish_flags_319b2(&mut self, flags: u32) -> Result<(), MshError> {
        self.inner.publish_flags_319b2(flags)
    }
}
