use super::*;
#[path = "../../../node_amount/native/tests.rs"]
mod node_amount_tests;
use crate::{control::node_visibility::VisibilityTotal, node_stage::cleanup::NodeCleanupHost};
use fparkan_msh::{
    animesh_pose::{PoseInterpolation, PoseNodeCache},
    change_node_flags_5500, count_component_nodes_57c0, first_component_node_5780,
    node_property::{
        node_property_51f0, NodePropertyAddress, NodePropertyScratch, NodePropertySource,
    },
    set_node_stage_5810, MeshNodeState, RuntimeNodeProperties, Slot, VisibleNodeTable,
};

const ONE: u32 = 0x3f80_0000;
const SCENE: u32 = 0x1122_3344;
const RESOURCE: u32 = 0x61a;
const SERIAL: u32 = 0x1000_0000;
const DESCRIPTOR: u32 = 0xc0_ffee;
const POSITIONED: u32 = 0x7654_3210;
const WORLD: [u32; 16] = [
    ONE,
    0,
    0,
    0x4000_0000,
    0,
    ONE,
    0,
    0x4040_0000,
    0,
    0,
    ONE,
    0x4080_0000,
    0,
    0,
    0,
    ONE,
];
const OBSERVED_NODE: [u32; 16] = [
    0xbe7f_79ce,
    0x3f77_105c,
    0x3da3_25d6,
    0x43d1_3e36,
    0xbf77_e5a6,
    0xbe7d_f144,
    0xbce8_0bb8,
    0x4433_8e01,
    0xbbf8_74a9,
    0xbdac_7508,
    0x3f7f_1534,
    0x3fe1_8970,
    0,
    0,
    0,
    ONE,
];

pub(in crate::node_stage::update) struct Fixture {
    pub providers: [[u32; 11]; 2],
    pub current_rows: [usize; 2],
    pub nodes: [RuntimeNodeProperties; 2],
    pub caches: [PoseNodeCache; 2],
    pub interpolation: PoseInterpolation,
    pub visible: VisibleNodeTable,
    pub motion: DetachedQueue<0x88>,
    pub class: u32,
    pub after_set_stage: Option<fn(&mut Self, &mut X87Stack)>,
    pub after_change_flags: Option<fn(&mut Self, &mut X87Stack)>,
    damage: DetachedQueue<RECORD_LEN>,
    property_scratch: NodePropertyScratch,
    totals: [u32; 4],
    counter: u32,
    services: FixtureServices,
    mxcsr: u32,
    cell: u32,
    target_override: u32,
}

pub(in crate::node_stage::update) struct FixtureServices {
    descriptor: [u32; 6],
    events: Vec<u32>,
    fallback_open: bool,
    pose: [u32; 16],
    published: Option<[u32; 16]>,
    scale: Option<[u32; 3]>,
    source_kind: u32,
    target_mode: u32,
    publish_arithmetic: Option<(u32, u32)>,
}

impl Fixture {
    pub(in crate::node_stage::update) fn new() -> Self {
        let mut visible = VisibleNodeTable::default();
        visible.rebuild_visible_nodes_93c0([0; 2]).unwrap();
        let mut providers = [[0; 11]; 2];
        for provider in &mut providers {
            provider[2] = 0x4409_8000;
            provider[3] = provider[2];
            provider[5] = ONE;
            provider[7] = 1;
            provider[9] = INVALID;
        }
        providers[0][1] = INVALID;
        Self {
            providers,
            current_rows: [0, 1],
            nodes: [INVALID, 0].map(|parent| RuntimeNodeProperties {
                parent,
                flags_upper: [0; 3],
                hidden: 0,
                own_phases: 0,
                world_rotation: 0,
                state: MeshNodeState {
                    visible_stage: 0x3333_3333,
                    type1_value_bits: ONE,
                },
            }),
            caches: [PoseNodeCache { valid: 1, flags: 0 }; 2],
            interpolation: PoseInterpolation {
                phase_words: [[0; 2]; 2],
                alpha: 0,
                weight: ONE,
                dirty: 0,
            },
            visible,
            motion: DetachedQueue::new(0),
            damage: DetachedQueue::from_slots(0, 0, vec![[0x99; RECORD_LEN]; 2]).unwrap(),
            class: 4,
            after_set_stage: None,
            after_change_flags: None,
            property_scratch: NodePropertyScratch::new(0, 0),
            totals: [0; 4],
            counter: INVALID,
            services: FixtureServices {
                descriptor: [1, 0, 0x4000_0000, ONE, ONE, 0],
                events: Vec::new(),
                fallback_open: false,
                pose: WORLD,
                published: None,
                scale: None,
                source_kind: 0,
                target_mode: 0,
                publish_arithmetic: None,
            },
            mxcsr: 0x1f80,
            cell: 0,
            target_override: 0,
        }
    }

    pub(in crate::node_stage::update) fn events(&self) -> &[u32] {
        &self.services.events
    }

    fn arm(&mut self) {
        self.providers[1][2] = 0;
        self.providers[1][5] = 0;
        self.providers[1][9] = 0;
        self.providers[1][10] = 2;
    }
}

fn provider_slot(field: StageProviderField) -> usize {
    match field {
        StageProviderField::Parent => 1,
        StageProviderField::Amount => 2,
        StageProviderField::ProcessedAmount => 3,
        StageProviderField::Ratio => 5,
        StageProviderField::Stage => 6,
        StageProviderField::Count => 7,
        StageProviderField::EffectIndex => 9,
        StageProviderField::Flags => 10,
    }
}

impl NodeStageHost for Fixture {
    type ProviderRow = usize;

    fn resolve_stage_provider(&mut self, ordinal: u32) -> Result<usize, HostError<Self>> {
        self.current_rows
            .get(ordinal as usize)
            .copied()
            .ok_or("missing provider")
    }

    fn read_stage_provider(
        &mut self,
        row: usize,
        field: StageProviderField,
    ) -> Result<u32, HostError<Self>> {
        Ok(self.providers[row][provider_slot(field)])
    }

    fn write_stage_provider(
        &mut self,
        row: usize,
        field: StageProviderField,
        value: u32,
    ) -> Result<(), HostError<Self>> {
        self.providers[row][provider_slot(field)] = value;
        Ok(())
    }

    fn motion_queue(&mut self) -> Result<&mut DetachedQueue<0x88>, HostError<Self>> {
        Ok(&mut self.motion)
    }

    fn set_mesh_stage(
        &mut self,
        stack: &mut X87Stack,
        ordinal: u32,
        stage: u32,
    ) -> Result<(), HostError<Self>> {
        self.services.events.push(0x5810_0000 | stage);
        set_node_stage_5810(&mut self.nodes, ordinal, stage).map_err(|_| "missing stage cell")?;
        if let Some(callback) = self.after_set_stage {
            callback(self, stack);
        }
        Ok(())
    }
}

impl NodeVisibilityContext for Fixture {
    type Error = &'static str;

    fn first_component_node(
        &mut self,
        _: &mut X87Stack,
        component: u32,
    ) -> Result<u32, Self::Error> {
        Ok(first_component_node_5780(&[0, 0], component).map_or(INVALID, |first| first as u32))
    }

    fn count_component_nodes(
        &mut self,
        _: &mut X87Stack,
        component: u32,
    ) -> Result<u32, Self::Error> {
        Ok(count_component_nodes_57c0(&[0, 0], component) as u32)
    }

    fn node_property(
        &mut self,
        stack: &mut X87Stack,
        ordinal: u32,
        selector: u32,
    ) -> Result<NodePropertyAddress, Self::Error> {
        let mut nodes = [0xff; 76];
        for (i, row) in nodes.chunks_exact_mut(38).enumerate() {
            row[8..10].copy_from_slice(&(i as u16).to_le_bytes());
            row[18..20].copy_from_slice(&(i as u16).to_le_bytes());
        }
        let slot = Slot {
            tri_start: 0,
            tri_count: 0,
            batch_start: 0,
            batch_count: 0,
            aabb_min: [0.0; 3],
            aabb_max: [0.0; 3],
            sphere_center: [0.0; 3],
            sphere_radius: 0.0,
            opaque: [ONE, ONE, 0, 0, 0],
        };
        let node = self
            .nodes
            .get(ordinal as usize)
            .ok_or("missing node property")?;
        let slots = [slot.clone(), slot];
        let source = NodePropertySource {
            flags_14: node.node_flags_54e0(&self.caches[ordinal as usize]),
            link_18: 0,
            model_node: ordinal,
            current_stage: node.state.visible_stage as i32,
            scale: [ONE; 3],
            model_nodes: Some(&nodes),
            model_slots: &slots,
        };
        let mut address = None;
        node_property_51f0(
            stack,
            &mut self.property_scratch,
            source,
            selector,
            &mut address,
        )
        .map_err(|_| "missing 51f0 backing")?;
        address.ok_or("missing property address")
    }

    fn read_property(&mut self, address: NodePropertyAddress) -> Result<u32, Self::Error> {
        Ok(self.property_scratch.read(address))
    }

    fn provider_flags(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        let row = self.resolve_stage_provider(ordinal)?;
        self.read_stage_provider(row, StageProviderField::Flags)
    }

    fn set_provider_flags(&mut self, ordinal: u32, flags: u32) -> Result<(), Self::Error> {
        let row = self.resolve_stage_provider(ordinal)?;
        self.write_stage_provider(row, StageProviderField::Flags, flags)
    }

    fn change_node_flags(
        &mut self,
        stack: &mut X87Stack,
        ordinal: u32,
        mode: u32,
        mask: u32,
    ) -> Result<(), Self::Error> {
        self.services.events.push(0x5500_0000);
        change_node_flags_5500(
            &mut self.nodes,
            &mut self.caches,
            &mut self.interpolation,
            &mut self.visible,
            ordinal as usize,
            mode,
            mask,
        )
        .map_err(|_| "visibility capacity")?;
        if let Some(callback) = self.after_change_flags {
            callback(self, stack);
        }
        Ok(())
    }

    fn provider_row_20(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        let row = self.resolve_stage_provider(ordinal)?;
        Ok(self.providers[row][8])
    }

    fn provider_mobility(&mut self, _: u32) -> Result<u32, Self::Error> {
        Ok(ONE)
    }

    fn total(&mut self, field: VisibilityTotal) -> Result<u32, Self::Error> {
        Ok(self.totals[field as usize])
    }

    fn set_total(&mut self, field: VisibilityTotal, bits: u32) -> Result<(), Self::Error> {
        self.totals[field as usize] = bits;
        Ok(())
    }

    fn recalculate_fca0(&mut self, _: &mut X87Stack) -> Result<(), Self::Error> {
        self.services.events.push(0xfca0);
        if self.class == 9 {
            Ok(())
        } else {
            Err("fixture has no class-specific load profile")
        }
    }
}

impl NodeCleanupHost for Fixture {
    type List = ();
    type Listener = u32;
    type Interface = u32;
    type Error = &'static str;

    fn scene_listener_list(&mut self, _: &mut X87Stack) -> Result<((), u32), Self::Error> {
        self.services.events.push(0x11af_0000);
        Ok(((), 4))
    }

    fn load_listener(&mut self, (): (), index: u32, _: &mut X87Stack) -> Result<u32, Self::Error> {
        Ok(index)
    }

    fn listener_ordinal(&mut self, listener: u32, _: &mut X87Stack) -> Result<u32, Self::Error> {
        self.services.events.push(0x4000_0000 | listener);
        Ok(u32::from(listener != 0))
    }

    fn query_interface(
        &mut self,
        listener: u32,
        iid: u32,
        _: &mut X87Stack,
    ) -> Result<Option<u32>, Self::Error> {
        assert_eq!(iid, 0x16);
        self.services.events.push(0x1600_0000 | listener);
        Ok((listener != 1).then_some(listener))
    }

    fn release(&mut self, listener: u32, _: &mut X87Stack) -> Result<(), Self::Error> {
        self.services.events.push(0x1c00_0000 | listener);
        Ok(())
    }
}

impl StageEffectServices for FixtureServices {
    type Error = &'static str;
    type Anchor = ();
    type Source = ();
    type Object = u32;
    type VariantSource = ();
    type OriginCalls = ();
    type EffectCalls = ();

    fn effect_catalog(&mut self) -> Result<(&[u32], u32), Self::Error> {
        Ok((&[DESCRIPTOR], 1))
    }
    fn descriptor_word(&mut self, descriptor: u32, offset: u32) -> Result<u32, Self::Error> {
        if descriptor != DESCRIPTOR {
            return Err("missing descriptor");
        }
        self.descriptor
            .get((offset / 4) as usize)
            .copied()
            .ok_or("missing descriptor word")
    }
    fn effect_anchor(&mut self, _: &mut SceneArithmetic<'_>) -> Result<Option<()>, Self::Error> {
        if self.source_kind != 0 {
            self.events.push(0x1145e);
        }
        Ok((self.source_kind >= 3).then_some(()))
    }
    fn anchor_words(&mut self, (): ()) -> Result<[u32; 5], Self::Error> {
        Ok([
            if self.source_kind == 3 { 0 } else { POSITIONED },
            0x9876_5432,
            0x1357_2468,
            0x1560_0001,
            0x2468_1000,
        ])
    }
    fn anchor_object(&mut self, (): ()) -> Result<u32, Self::Error> {
        Ok(POSITIONED)
    }
    fn anchor_direction(&mut self, (): ()) -> Result<[u32; 3], Self::Error> {
        Ok([0x3f40_0000, 0x4000_0000, 0xbf80_0000])
    }
    fn resolve_effect_source(
        &mut self,
        _: &mut SceneArithmetic<'_>,
        (): (),
        selector: u32,
    ) -> Result<(), Self::Error> {
        assert_eq!(selector, 10);
        self.events.push(0x114aa);
        Ok(())
    }
    fn source_direction(&mut self, (): ()) -> Result<[u32; 3], Self::Error> {
        Ok([ONE, 0x4040_0000, 0x40a0_0000])
    }
    fn source_variant_selector(&mut self, (): ()) -> Result<u32, Self::Error> {
        Ok(0xf012_7acb)
    }
    fn lookup_effect_object(
        &mut self,
        _: &mut SceneArithmetic<'_>,
        id: u32,
    ) -> Result<Option<u32>, Self::Error> {
        if id == POSITIONED {
            self.events.push(0x114cf);
            Ok((self.source_kind >= 5).then_some(id))
        } else {
            assert!(matches!(id, SCENE | 0x1983_1100));
            self.events.push(0x11783);
            Ok((self.target_mode != 0).then_some(id))
        }
    }
    fn query_variant_source(
        &mut self,
        _: &mut SceneArithmetic<'_>,
        object: u32,
        iid: u32,
    ) -> Result<Option<()>, Self::Error> {
        assert_eq!((object, iid), (POSITIONED, 0x0d));
        self.events.push(0x114ec);
        Ok((self.source_kind == 6).then_some(()))
    }
    fn effect_variant(
        &mut self,
        _: &mut SceneArithmetic<'_>,
        (): (),
        selector: u32,
    ) -> Result<u32, Self::Error> {
        assert_eq!(selector, 0xf012_7acb);
        self.events.push(0x114fd);
        Ok(3)
    }
    fn effect_origin_calls(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
    fn effect_origin(
        &mut self,
        _: &mut SceneArithmetic<'_>,
        (): (),
        pair: &[u8; 8],
        selector: u32,
    ) -> Result<[u32; 4], Self::Error> {
        verify_pair(pair);
        assert_eq!(selector, 2);
        self.events.push(0x1158a);
        Ok([self.pose[3], self.pose[7], self.pose[11], 0x3f40_0000])
    }
    fn effect_object_flags(
        &mut self,
        _: &mut SceneArithmetic<'_>,
        _: u32,
    ) -> Result<u32, Self::Error> {
        self.events.push(0x1178d);
        Ok(u32::from(self.target_mode == 2))
    }
    fn open_effect_resource(
        &mut self,
        _: &mut SceneArithmetic<'_>,
        descriptor: u32,
        archive: u32,
        name: u32,
    ) -> Result<u32, Self::Error> {
        assert_eq!((descriptor, name), (DESCRIPTOR, archive + 0x20));
        if archive == 0x18 {
            self.events.push(0x11805);
            Ok(RESOURCE)
        } else {
            assert_eq!(archive, if self.source_kind == 3 { 0x2d8 } else { 0x118 });
            self.events.push(0x117ed);
            Ok(if self.fallback_open {
                INVALID
            } else {
                RESOURCE
            })
        }
    }
    fn effect_manager_calls(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
    fn create_scene_effect(
        &mut self,
        _: &mut SceneArithmetic<'_>,
        (): (),
        resource: u32,
        pair: &[u8; 8],
        serial: u32,
    ) -> Result<(), Self::Error> {
        assert_eq!((resource, serial), (RESOURCE, SERIAL));
        verify_pair(pair);
        self.events.push(0x1184f);
        Ok(())
    }
    fn publish_effect_matrix(
        &mut self,
        arithmetic: &mut SceneArithmetic<'_>,
        serial: u32,
        selector: u32,
        matrix: &[u32; 16],
    ) -> Result<(), Self::Error> {
        assert_eq!((serial, selector), (SERIAL, 2));
        self.events.push(0x1186a);
        self.published = Some(*matrix);
        if let Some((mxcsr, cell)) = self.publish_arithmetic {
            *arithmetic.mxcsr = mxcsr;
            *arithmetic.cell = cell;
        }
        Ok(())
    }
    fn publish_effect_scale(
        &mut self,
        arithmetic: &mut SceneArithmetic<'_>,
        serial: u32,
        scale: &[u32; 3],
    ) -> Result<(), Self::Error> {
        assert_eq!(serial, SERIAL);
        self.events.push(0x11897);
        self.scale = Some(*scale);
        if let Some(state) = self.publish_arithmetic {
            assert_eq!((*arithmetic.mxcsr, *arithmetic.cell), state);
        }
        Ok(())
    }
}

impl StageEffectHost for Fixture {
    type Services = FixtureServices;
    type Matrix = bool;

    fn stage_effect_access(&mut self) -> StageEffectAccess<'_, Self::Services> {
        StageEffectAccess {
            calls: &mut self.services,
            mxcsr: &mut self.mxcsr,
            cell: &mut self.cell,
        }
    }

    fn effect_owner_word(&mut self, field: EffectOwnerField) -> Result<u32, HostError<Self>> {
        Ok(match field {
            EffectOwnerField::Class => self.class,
            EffectOwnerField::Counter => self.counter,
            EffectOwnerField::TargetOverride => self.target_override,
            EffectOwnerField::DamageMultiplier => 0x4280_0000,
        })
    }
    fn set_effect_counter(&mut self, counter: u32) -> Result<(), HostError<Self>> {
        self.counter = counter;
        Ok(())
    }
    fn effect_scene_id(&mut self, _: &mut X87Stack) -> Result<u32, HostError<Self>> {
        Ok(SCENE)
    }
    fn effect_node_matrix(
        &mut self,
        _: &mut X87Stack,
        ordinal: u32,
        selector: u32,
    ) -> Result<bool, HostError<Self>> {
        assert_eq!((ordinal, selector), (1, 2));
        self.services.events.push(0x115c3);
        Ok(false)
    }
    fn effect_scene_matrix(
        &mut self,
        _: &mut X87Stack,
        selector: u32,
    ) -> Result<bool, HostError<Self>> {
        assert_eq!(selector, 2);
        self.services.events.push(0x115d3);
        Ok(true)
    }
    fn effect_matrix(&mut self, scene: bool) -> Result<&[u32; 16], HostError<Self>> {
        Ok(if scene { &WORLD } else { &self.services.pose })
    }
    fn damage_queue(&mut self) -> Result<&mut DetachedQueue<RECORD_LEN>, HostError<Self>> {
        Ok(&mut self.damage)
    }
}

fn verify_pair(pair: &[u8; 8]) {
    assert_eq!(pair[..4], SCENE.to_le_bytes());
    assert_eq!(pair[4..], 1_u32.to_le_bytes());
}

#[test]
fn stage_effect_callbacks_share_the_owners_arithmetic() {
    let mut fixture = Fixture::new();
    fixture.arm();
    fixture.services.publish_arithmetic = Some((0x1fa0, 0x3f7f_f800));
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    assert_eq!(
        crate::node_stage::update::update_stage_11220(&mut fixture, &mut stack, &mut errno, 1, 1),
        Ok(true)
    );
    assert_eq!((fixture.mxcsr, fixture.cell), (0x1fa0, 0x3f7f_f800));
}

#[test]
fn stage_creation_publishes_the_native_record_and_sequence() {
    use crate::node_stage::update::update_stage_11220;

    let mut fixture = Fixture::new();
    fixture.arm();
    fixture.services.pose = OBSERVED_NODE;
    fixture.services.target_mode = 1;
    fixture.target_override = 0x1983_1100;
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0x8235_1300;
    assert_eq!(
        update_stage_11220(&mut fixture, &mut stack, &mut errno, 1, 1),
        Ok(true)
    );
    let record: Vec<_> = fixture
        .damage
        .active_rows()
        .unwrap()
        .next()
        .unwrap()
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect();
    assert_eq!(
        record,
        [
            DESCRIPTOR,
            SCENE,
            1,
            0,
            0xffff_fffe,
            INVALID,
            0x1983_1100,
            0x43d1_3e36,
            0x4433_8e01,
            0x3fe1_8970,
            0x3f77_105c,
            0xbe7d_f144,
            0xbdac_7508,
            0x4409_8000,
            0x3fc0_0000,
            0,
            0,
            SERIAL,
        ]
    );
    assert_eq!(
        fixture.services.published,
        Some([
            0x3f77_105c,
            0x3e7e_df56,
            0x3da7_0bf9,
            0x43d1_3e36,
            0xbe7d_f144,
            0x3f77_f7fb,
            0xbcab_b292,
            0x4433_8e01,
            0xbdac_7508,
            0,
            0x3f7f_1d4b,
            0x3fe1_8970,
            0,
            0,
            0,
            ONE,
        ])
    );
    assert_eq!(fixture.services.scale, Some([0x3fc0_0000; 3]));
    assert_eq!(
        fixture.services.events,
        [
            0x1158a,
            0x115c3,
            0x115d3,
            0x11783,
            0x1178d,
            0x11805,
            0x1184f,
            0x1186a,
            0x11897,
            0x11af_0000,
            0x4000_0000,
            0x4000_0001,
            0x1600_0001,
            0x4000_0002,
            0x1600_0002,
            0x1c00_0002,
            0x4000_0003,
            0x1600_0003,
            0x1c00_0003,
            0x5810_0000,
        ]
    );
    assert_eq!(fixture.counter, 0);
    assert_eq!(fixture.providers[1][6], 1);
    assert_eq!(fixture.providers[1][10], 0x202);
    assert_eq!(fixture.providers[1][3], 0);
    assert_eq!(stack.status, 0x0120);
    assert_eq!(stack.tags, 0xffff);
    assert_eq!(errno, 0x8235_1300);
}

#[test]
#[ignore = "requires the GOG EXPL resource and the SHA-checked x86 Control stage oracle"]
fn complete_effect_branches_match_original() {
    use crate::node_stage::update::update_stage_11220;
    use std::{path::Path, process::Command};

    const REQUEST: usize = 884;
    const RESPONSE: usize = 400;
    // Actor class, object result, target override, source kind, variant load
    // failure, descriptor axis, and the coefficient used by the target path.
    let mut cases = vec![
        [4, 0, 0, 0, 0, 0, 0],
        [4, 1, 0x1983_1100, 0, 0, 0, 0],
        [4, 2, 0, 0, 0, 0, 0],
        [9, 0, 0, 0, 0, 0, 0],
        [4, 1, 0, 0, 0, 0, 0x3fc0_0000],
    ];
    cases.extend([1, 2, 3, 4, 5, 6, 7, 8, INVALID].map(|mode| [4, 0, 0, 0, 0, mode, 0]));
    cases.extend((1..=6).map(|source| [4, 0, 0, source, 0, 7, 0]));
    cases.extend([3, 6].map(|source| [4, 0, 0, source, 1, 7, 0]));

    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("set FPARKAN_GOG_ROOT");
    let descriptor = fparkan_assets::load_resource_entry_bytes_from_root(
        Path::new(&root),
        "system.rlb",
        "explode_rbr_l.exp",
    )
    .unwrap();
    assert_eq!(descriptor.len(), 792);
    let header: [u32; 6] = std::array::from_fn(|i| {
        u32::from_le_bytes(descriptor[4 * i..4 * i + 4].try_into().unwrap())
    });
    assert_eq!((header[0], header[5]), (1, 0));

    let inputs: Vec<_> = cases
        .iter()
        .map(|case| {
            let mut packet = Vec::with_capacity(REQUEST + RESPONSE);
            for word in case.iter().chain(&OBSERVED_NODE) {
                packet.extend(word.to_le_bytes());
            }
            packet.extend(descriptor.as_ref());
            assert_eq!(packet.len(), REQUEST);
            packet.resize(REQUEST + RESPONSE, 0);
            packet
        })
        .collect();
    let exe = std::env::var_os("FPARKAN_CONTROL_NODE_UPDATE_ORACLE")
        .expect("set FPARKAN_CONTROL_NODE_UPDATE_ORACLE");
    let dll = std::env::var_os("FPARKAN_ANIMESH_DLL").expect("set FPARKAN_ANIMESH_DLL");
    let mut command = Command::new(exe);
    command.arg(dll).arg("--effect-vectors");
    let original = crate::oracle::standalone_results(command, REQUEST, RESPONSE, &inputs);
    assert_eq!(original.len(), cases.len());

    for ([class, target, override_id, source, fallback, mode, coefficient], (ret, expected)) in
        cases.into_iter().zip(original)
    {
        assert_eq!(ret, 0);
        let mut fixture = Fixture::new();
        fixture.arm();
        fixture.class = class;
        fixture.services.target_mode = target;
        fixture.target_override = override_id;
        fixture.services.source_kind = source;
        fixture.services.fallback_open = fallback != 0;
        fixture.services.pose = OBSERVED_NODE;
        fixture.services.descriptor = header;
        fixture.services.descriptor[1] = coefficient;
        fixture.services.descriptor[5] = mode;
        let mut stack = X87Stack::EMPTY;
        let mut errno = 0x8235_1300;
        assert_eq!(
            update_stage_11220(&mut fixture, &mut stack, &mut errno, 1, 1),
            Ok(true)
        );
        let row = fixture.providers[1];
        let response = [
            row[6],
            fixture.nodes[1].state.visible_stage,
            row[3],
            row[10],
            fixture.damage.count(),
            fixture.counter,
            errno,
            u32::from(stack.status),
            u32::from(stack.tags),
            fixture.mxcsr,
            fixture.services.events.len() as u32,
        ];
        let mut actual = Vec::with_capacity(RESPONSE);
        for word in response {
            actual.extend(word.to_le_bytes());
        }
        actual.extend(fixture.damage.active_rows().unwrap().next().unwrap());
        for word in fixture
            .services
            .published
            .unwrap()
            .into_iter()
            .chain(fixture.services.scale.unwrap())
        {
            actual.extend(word.to_le_bytes());
        }
        assert!(fixture.services.events.len() <= 32);
        for word in fixture
            .services
            .events
            .into_iter()
            .chain(std::iter::repeat(0))
            .take(32)
        {
            actual.extend(word.to_le_bytes());
        }
        for register in stack.st {
            actual.extend(register);
        }
        assert_eq!(actual.len(), RESPONSE);
        let expected = &expected[REQUEST..];
        if actual != expected {
            let at = actual
                .iter()
                .zip(expected)
                .position(|(a, b)| a != b)
                .unwrap();
            panic!("Control.dll 0x11220 class {class}, target {target}, source {source}, mode {mode}, fallback {fallback}, byte {at:#x}: Rust {:02x}, DLL {:02x}", actual[at], expected[at]);
        }
    }
}
