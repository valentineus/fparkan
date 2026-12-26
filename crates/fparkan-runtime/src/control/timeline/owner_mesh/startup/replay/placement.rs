//! AutoDemo owner 0, from the TMA transform to the root seen at +0x9510.

use super::{MissionObjectDraft, MshError, OwnerMesh, Part, SceneArithmetic, X87Stack};
use crate::{MissionAssets, TerrainWorld};

mod ground;
use fparkan_msh::animesh_scene::{
    scene_matrix_2470, scene_notify_1ba0,
    setter::{set_scene_matrix_1fb0, SceneSetHost, SceneSetInput},
    SceneMatrixRequest, SceneMatrixSource, SceneNotifications, SceneSubscriberSlot, SceneTransform,
};
use fparkan_x87::{
    iron3d::placement::{
        place_778d0, GroundHit, GroundProbe, PlacementError, PlacementFields, PlacementHost,
        PlacementRow, SchemeCreation,
    },
    misload::placement::placement_matrix_01d80,
};

pub(super) struct InitialPlacement {
    capture: Part,
    matrix: [u32; 16],
}

struct Ground<'a> {
    capture: &'a Part,
    terrain: &'a TerrainWorld,
    assets: &'a MissionAssets,
    children: &'a str,
    top: u32,
}

// The scheme call is the last recorded boundary, before its nested creation
// sequence. No return value or post-creation clan update is inferred here.
#[derive(Debug, PartialEq)]
struct AtCreation;

impl<'a> PlacementHost for Ground<'a> {
    type Game = u32;
    type Context = u32;
    type World = &'a TerrainWorld;
    type Resource = u32;
    type Error = AtCreation;

    fn game_5ba60(&mut self) -> Result<u32, AtCreation> {
        Ok(self.capture.word("game"))
    }

    fn context_1c(&mut self, game: u32) -> Result<u32, AtCreation> {
        assert_eq!(game, self.capture.word("game"));
        Ok(self.capture.word("context"))
    }

    fn probe_z_718_c(&mut self, context: u32) -> Result<u32, AtCreation> {
        assert_eq!(context, self.capture.word("context"));
        Ok(self.top)
    }

    fn world_cd05e(&mut self) -> Result<Self::World, AtCreation> {
        Ok(self.terrain)
    }

    fn ground_probe(
        &mut self,
        world: Self::World,
        row: &mut PlacementRow,
        stack: &mut X87Stack,
        request: &GroundProbe,
        hit: &mut GroundHit,
    ) -> Result<u32, AtCreation> {
        let input = self.capture;
        assert!(std::ptr::eq(world, self.terrain));
        assert_eq!(row.matrix, input.matrix("tma_matrix"));
        assert_eq!(request.kind, 2);
        assert_eq!(
            request.origin,
            ["ground_x", "ground_y", "ground_probe_z"].map(|key| input.word(key))
        );
        assert_eq!(
            request.filter,
            [input.word("ground_flags"), 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(hit.prefix, [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX]);
        assert_eq!(hit.tail, [None; 4]);
        let result = ground::cast(self, request, hit, stack);
        let words = input.words("contact");
        assert_eq!(hit.prefix, words[..5]);
        for (dest, &word) in hit.tail.iter().zip(&words[5..]) {
            assert_eq!(*dest, Some(word));
        }
        assert_eq!(u32::from(stack.tags), input.word("hit_tw"));
        assert_eq!(u32::from(stack.status), input.word("hit_sw"));
        assert_eq!(result, input.word("ground_eax"));
        Ok(result)
    }

    fn game_byte(&mut self, game: u32, offset: u32) -> Result<u8, AtCreation> {
        assert_eq!(game, self.capture.word("game"));
        Ok(self.capture.words("game_bytes")[(offset - 0xe4) as usize] as u8)
    }

    fn create_object_from_scheme(&mut self, args: SchemeCreation<'_>) -> Result<u32, AtCreation> {
        assert_eq!(
            [
                args.resource,
                args.raw_after_resource,
                args.one,
                args.outer,
                args.argument,
                args.flags,
                args.identity_or_clan_raw
            ]
            .as_slice(),
            self.capture.words("create_args")
        );
        assert_eq!(*args.matrix, self.capture.matrix("create_matrix"));
        Err(AtCreation)
    }

    fn update_clan(&mut self, _: u32, _: u32, _: u32, _: u32) -> Result<(), AtCreation> {
        panic!("capture ends inside the scheme call")
    }
}

fn check_fp(part: &Part, field: &str, arithmetic: &SceneArithmetic<'_>) {
    assert_eq!(
        [
            0x7f,
            arithmetic.stack.status.into(),
            arithmetic.stack.tags.into(),
            *arithmetic.mxcsr
        ]
        .as_slice(),
        part.words(field),
        "{field}"
    );
}

impl InitialPlacement {
    pub(super) fn from_mission(
        draft: &MissionObjectDraft,
        terrain: &TerrainWorld,
        assets: &MissionAssets,
    ) -> Self {
        let mut records = Part::read_rows("FPARKAN_ANIMESH_OWNER_PLACEMENT_REPLAY");
        assert_eq!(records.len(), 1);
        let capture = records.pop().unwrap();
        let raw = capture.words("row");
        let matrix = placement_matrix_01d80(
            &mut X87Stack::EMPTY.clone(),
            draft.position.map(f32::to_bits),
            draft.orientation_raw.map(f32::to_bits),
        );
        assert_eq!(matrix, capture.matrix("tma_matrix"));
        assert_eq!(raw[17..20], draft.scale.map(f32::to_bits));
        let mut row = PlacementRow {
            prefix: raw[0],
            matrix,
            fields: PlacementFields {
                opaque_44: draft.scale.map(f32::to_bits),
                raw_after_resource: draft.raw_after_resource,
                identity_or_clan_raw: draft.identity_or_clan_raw,
                opaque_58: raw[22],
                resource: raw[23],
                opaque_60: raw[24..27].try_into().unwrap(),
                argument: raw[27],
            },
        };
        assert_eq!(row.fields.opaque_44, raw[17..20]);
        let top = terrain
            .landscape_collision()
            .unwrap()
            .probe_top(&mut X87Stack::EMPTY.clone())
            .unwrap();
        let children = ground::input("FPARKAN_TERRAIN_CHILDREN_REPLAY");
        let mut host = Ground {
            capture: &capture,
            terrain,
            assets,
            children: &children,
            top,
        };
        let fp = capture.words("probe_fp");
        assert_eq!((fp[0], fp[2]), (0x7f, 0xffff));
        let mut stack = ground::before_probe(&children, &row.matrix, top);
        assert_eq!(fp[1], u32::from(stack.status));
        assert_eq!(fp[2], u32::from(stack.tags));
        let result = place_778d0(
            &mut host,
            &mut row,
            &mut stack,
            capture.word("update") as u8,
            capture.word("outer"),
        );
        assert_eq!(result, Err(PlacementError::Host(AtCreation)));
        assert_eq!(row.matrix, capture.matrix("grounded_matrix"));
        assert_eq!(u32::from(stack.status), capture.word("store_sw"));
        assert_eq!(u32::from(stack.tags), capture.word("store_tw"));
        let mut mxcsr = fp[3];
        check_fp(
            &capture,
            "create_fp",
            &SceneArithmetic {
                stack: &mut stack,
                mxcsr: &mut mxcsr,
                cell: &mut 0,
            },
        );
        Self {
            capture,
            matrix: row.matrix,
        }
    }

    pub(super) fn scene_word(&self) -> u32 {
        self.capture.word("scene_id_set")
    }

    pub(super) fn install(
        self,
        mesh: &mut OwnerMesh,
        stack: &mut X87Stack,
        cell: &mut u32,
    ) -> Result<(), MshError> {
        let input = &self.capture;
        let entry = input.words("scene_before");
        let ready = input.word("ready_before").to_le_bytes();
        // World3D +0x7d45 has the pending parent as an argument. At this
        // instruction the scene itself still has no parent or children.
        assert_ne!(input.word("scene_parent"), 0);
        let mut scene = SceneTransform {
            parent: None,
            joint: input.word("scene_joint") as i32,
            provider: Some(input.word("provider")),
            local: entry[..16].try_into().unwrap(),
            relative: entry[16..32].try_into().unwrap(),
            world: entry[32..].try_into().unwrap(),
            local_ready: ready[0],
            relative_ready: ready[1],
            world_ready: ready[2],
        };
        assert_eq!(*mesh.pose.view().root_world, input.matrix("root_before"));
        assert_eq!(
            *mesh.pose.view().world_dirty,
            input.word("mesh_flags_before").to_le_bytes()[1]
        );
        let fp = input.words("setter_fp");
        assert_eq!((fp[0], fp[2]), (0x7f, u32::from(stack.tags)));
        stack.status = fp[1] as u16;
        let mut mxcsr = fp[3];
        let mut arithmetic = SceneArithmetic {
            stack,
            mxcsr: &mut mxcsr,
            cell,
        };
        let mut host = Setter {
            mesh,
            input,
            matrix: self.matrix,
            subscribers: input.words("subscribers").try_into().unwrap(),
            deliveries: Vec::new(),
        };
        set_scene_matrix_1fb0(
            &mut scene,
            input.word("scene_selector"),
            SceneSetInput::External(input.word("setter_input")),
            &mut arithmetic,
            &mut host,
        )?;
        assert_eq!(
            host.deliveries,
            [8, 9]
                .into_iter()
                .flat_map(|kind| host.subscribers.map(|id| (id, kind)))
                .collect::<Vec<_>>()
        );
        assert_eq!(scene.local, input.matrix("local_matrix"));
        assert_eq!(scene.relative, self.matrix);
        assert_eq!(scene.world, input.matrix("world_matrix"));
        assert_eq!(
            [scene.local_ready, scene.relative_ready, scene.world_ready],
            input.word("ready_after").to_le_bytes()[..3]
        );
        assert_eq!(
            *host.mesh.pose.view().root_world,
            input.matrix("mesh_root_world")
        );
        assert_eq!(*host.mesh.pose.view().world_dirty, 1);
        check_fp(input, "return_fp", &arithmetic);
        Ok(())
    }
}

struct Setter<'a> {
    mesh: &'a mut OwnerMesh,
    input: &'a Part,
    matrix: [u32; 16],
    subscribers: [u32; 3],
    deliveries: Vec<(u32, u32)>,
}

impl SceneSetHost for Setter<'_> {
    fn input_matrix(&self, address: u32) -> Option<&[u32; 16]> {
        (address == self.input.word("setter_input")).then_some(&self.matrix)
    }

    fn source_138(&self) -> Option<u32> {
        Some(self.input.word("source"))
    }
    fn child_count_14(&self) -> i32 {
        0
    }
    fn child_at_10(&self, _: usize) -> Option<u32> {
        panic!("no children during initial placement")
    }

    fn notify(
        &mut self,
        receiver: u32,
        source: u32,
        kind: u32,
        scene: &mut SceneTransform,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        assert_eq!(receiver, self.input.word("scene"));
        assert_eq!(source, receiver);
        scene_notify_1ba0(
            receiver,
            source,
            kind,
            &mut Broker {
                host: self,
                scene,
                arithmetic,
            },
        )
    }

    fn invalidate_child(
        &mut self,
        _: u32,
        _: &mut SceneTransform,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        panic!("no child at initial placement")
    }

    fn query(
        &mut self,
        _: SceneMatrixRequest,
        _: &mut SceneTransform,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<SceneMatrixSource, MshError> {
        panic!("no parent at initial placement")
    }
}

struct Broker<'a, 'b, 'c> {
    host: &'a mut Setter<'b>,
    scene: &'a mut SceneTransform,
    arithmetic: &'a mut SceneArithmetic<'c>,
}

impl SceneNotifications for Broker<'_, '_, '_> {
    fn invalidate(&mut self, _: u32) -> Result<(), MshError> {
        panic!("unexpected invalidation")
    }

    fn subscriber(&self, scene: u32, slot: SceneSubscriberSlot) -> Option<u32> {
        assert_eq!(scene, self.host.input.word("scene"));
        let index = match slot {
            SceneSubscriberSlot::First => 0,
            SceneSubscriberSlot::Second => 1,
            SceneSubscriberSlot::Third => 2,
        };
        Some(self.host.subscribers[index])
    }

    fn notify(&mut self, receiver: u32, code: u32, packet: &mut [u32; 2]) -> Result<(), MshError> {
        let [kind, source] = *packet;
        let input = self.host.input;
        assert_eq!(code, 0x15);
        assert_eq!(source, input.word("scene"));
        self.host.deliveries.push((receiver, kind));
        // Only the model callback is inside the recorded boundary.
        if receiver == self.host.subscribers[0] {
            let scene = &mut *self.scene;
            let arithmetic = &mut *self.arithmetic;
            self.host
                .mesh
                .scene_changed(kind, Some(input.word("scene")), |id, selector| {
                    assert_eq!(id, source);
                    assert_eq!(kind, 9);
                    assert_eq!(selector, 2);
                    check_fp(input, "notification_fp", arithmetic);
                    let mut slot = None;
                    scene_matrix_2470(
                        scene,
                        selector,
                        &mut slot,
                        arithmetic.mxcsr,
                        arithmetic.stack,
                        |_, _, _, _, _| panic!("unexpected parent or joint"),
                    )?;
                    Ok(*scene.matrix(slot.unwrap()))
                })?;
        }
        Ok(())
    }
}
