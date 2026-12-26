use super::super::{set_scene_matrix_1fb0, SceneArithmetic, SceneSetHost, SceneSetInput};
use crate::animesh::scene::{
    mesh_scene_changed_72bd, scene_matrix_2470, scene_notify_1ba0, SceneMatrixRequest,
    SceneMatrixSource, SceneNotifications, SceneSubscriberSlot, SceneTransform,
};
use crate::MshError;
use fparkan_x87::X87Stack;

fn hex(text: &str) -> u32 {
    u32::from_str_radix(text, 16).unwrap()
}

fn words<const N: usize>(text: &str) -> [u32; N] {
    text.split(',')
        .map(hex)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

struct LiveHost {
    owner_input: u32,
    input: [u32; 16],
    scene_id: u32,
    parent_id: u32,
    child: u32,
    listeners: [u32; 3],
    parent: [u32; 16],
    mesh_world: [u32; 16],
    mesh_dirty: u8,
    composition_state: (u16, u16, u32),
    query_count: u32,
    invalidate_count: u32,
    copy: Option<([u32; 16], [u32; 16], u8)>,
}

struct Broker<'a, 'b> {
    host: &'a mut LiveHost,
    scene: &'a mut SceneTransform,
    arithmetic: &'a mut SceneArithmetic<'b>,
}

impl SceneNotifications for Broker<'_, '_> {
    fn invalidate(&mut self, _: u32) -> Result<(), MshError> {
        panic!("this scene receives only its own kinds 8 and 9 in this capture")
    }

    fn subscriber(&self, scene: u32, slot: SceneSubscriberSlot) -> Option<u32> {
        assert_eq!(scene, self.host.scene_id);
        let index = match slot {
            SceneSubscriberSlot::First => 0,
            SceneSubscriberSlot::Second => 1,
            SceneSubscriberSlot::Third => 2,
        };
        Some(self.host.listeners[index])
    }

    fn notify(
        &mut self,
        subscriber: u32,
        code: u32,
        packet: &mut [u32; 2],
    ) -> Result<(), MshError> {
        if subscriber != self.host.listeners[0] {
            // The live record captures these listeners' identities, not their bodies.
            return Ok(());
        }
        assert_eq!(code, 0x15);
        let [kind, source] = *packet;
        let (root_world, dirty) = (&mut self.host.mesh_world, &mut self.host.mesh_dirty);
        let scene = &mut *self.scene;
        let arithmetic = &mut *self.arithmetic;
        let mut source_world = None;
        mesh_scene_changed_72bd(
            kind,
            Some(self.host.scene_id),
            root_world,
            dirty,
            |receiver, selector| {
                assert_eq!(receiver, source);
                let mut output = None;
                scene_matrix_2470(
                    scene,
                    selector,
                    &mut output,
                    arithmetic.mxcsr,
                    arithmetic.stack,
                    |_, _, _, _, _| panic!("captured scene world cache is ready"),
                )?;
                let matrix = *scene.matrix(output.unwrap());
                source_world = Some(matrix);
                Ok(matrix)
            },
        )?;
        if let Some(source_world) = source_world {
            assert!(self
                .host
                .copy
                .replace((source_world, *root_world, *dirty))
                .is_none());
        }
        Ok(())
    }
}

impl SceneSetHost for LiveHost {
    fn input_matrix(&self, id: u32) -> Option<&[u32; 16]> {
        assert_eq!(id, self.owner_input);
        Some(&self.input)
    }

    fn source_138(&self) -> Option<u32> {
        Some(self.scene_id)
    }

    fn child_count_14(&self) -> i32 {
        1
    }

    fn child_at_10(&self, index: usize) -> Option<u32> {
        assert_eq!(index, 0);
        Some(self.child)
    }

    fn notify(
        &mut self,
        receiver: u32,
        source: u32,
        kind: u32,
        scene: &mut SceneTransform,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        if receiver == self.scene_id {
            scene_notify_1ba0(
                receiver,
                source,
                kind,
                &mut Broker {
                    host: self,
                    scene,
                    arithmetic,
                },
            )?;
        }
        Ok(())
    }

    fn invalidate_child(
        &mut self,
        child: u32,
        _: &mut SceneTransform,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        assert_eq!(child, self.child);
        // Ngi32 composition only uses SSE. Before this live child callback the
        // x87 state still corresponds to the recorded composition boundary.
        assert_eq!(arithmetic.stack.status, self.composition_state.0);
        assert_eq!(arithmetic.stack.tags, self.composition_state.1);
        assert_eq!(*arithmetic.mxcsr, self.composition_state.2);
        self.invalidate_count += 1;
        Ok(())
    }

    fn query(
        &mut self,
        request: SceneMatrixRequest,
        _: &mut SceneTransform,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<SceneMatrixSource, MshError> {
        assert_eq!(
            request,
            SceneMatrixRequest::Parent {
                parent: self.parent_id,
                selector: 2
            }
        );
        self.query_count += 1;
        Ok(SceneMatrixSource::Words(self.parent))
    }
}

#[test]
#[ignore = "set FPARKAN_ANIMESH_SCENE_SET_LIVE_REPLAY to scene-setter-live.tsv"]
fn attached_transform_matches_live_setter_and_mesh_publication() {
    let path = std::env::var_os("FPARKAN_ANIMESH_SCENE_SET_LIVE_REPLAY").unwrap();
    let data = std::fs::read_to_string(path).unwrap();
    let mut lines = data.lines();
    let columns: Vec<_> = lines.next().unwrap().split('\t').collect();
    let mut rows = 0;
    let mut signed_zero_only = false;
    for line in lines {
        let fields: Vec<_> = line.split('\t').collect();
        assert_eq!(fields.len(), columns.len());
        let read = |name| fields[columns.iter().position(|key| *key == name).unwrap()];
        let word = |name| hex(read(name));
        let matrix = |name| words::<16>(read(name));
        assert_eq!(read("seq").parse::<u32>().unwrap(), rows);
        assert_eq!(word("cw_before"), 0x007f);
        assert_eq!(word("tw_before"), 0xffff);
        let ready = word("ready_before").to_le_bytes();
        let mut scene = SceneTransform {
            parent: Some(word("parent_before")),
            joint: word("joint_before") as i32,
            provider: None,
            local: matrix("local_before"),
            relative: matrix("relative_before"),
            world: matrix("world_before"),
            local_ready: ready[0],
            relative_ready: ready[1],
            world_ready: ready[2],
        };
        assert_eq!(word("provider_before"), 0);
        assert_eq!(word("child_count_before"), 1);
        assert_eq!(word("iface_before"), word("scene"));
        let mesh_flags = word("mesh_flags_before").to_le_bytes();
        let mut host = LiveHost {
            owner_input: word("input"),
            input: matrix("request_before"),
            scene_id: word("iface_before"),
            parent_id: word("compose_parent"),
            child: words::<1>(read("child_ids_before"))[0],
            listeners: words(read("listeners_before")),
            parent: matrix("parent_words"),
            mesh_world: matrix("mesh_world_before"),
            mesh_dirty: mesh_flags[1],
            composition_state: (
                word("compose_sw") as u16,
                word("compose_tw") as u16,
                word("compose_mxcsr"),
            ),
            query_count: 0,
            invalidate_count: 0,
            copy: None,
        };
        assert_eq!(host.listeners[0], word("mesh") + 4);
        let old_world = scene.world;
        let mut stack = X87Stack {
            status: word("sw_before") as u16,
            ..X87Stack::EMPTY
        };
        let mut mxcsr = word("mxcsr_before");
        let mut cell = 0;
        let mut arithmetic = SceneArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        };
        let input = SceneSetInput::External(host.owner_input);
        set_scene_matrix_1fb0(&mut scene, 2, input, &mut arithmetic, &mut host).unwrap();
        assert_eq!(host.query_count, 1, "row {rows}");
        assert_eq!(host.invalidate_count, 1, "row {rows}");
        assert_eq!(scene.local, matrix("local_after"), "row {rows}");
        assert_eq!(scene.relative, matrix("relative_after"), "row {rows}");
        assert_eq!(scene.world, matrix("world_after"), "row {rows}");
        let ready_after = [
            scene.local_ready,
            scene.relative_ready,
            scene.world_ready,
            ready[3],
        ];
        assert_eq!(u32::from_le_bytes(ready_after), word("ready_after"));
        let (source, mesh, dirty) = host.copy.expect("the capture has one mesh publication");
        assert_eq!(read("event"), "9");
        assert_eq!(read("copies"), "1");
        assert_eq!(source, matrix("world_at_copy"));
        assert_eq!(mesh, matrix("mesh_at_copy"));
        assert_eq!(host.mesh_world, matrix("mesh_world_after"));
        let mesh_flags = |world_dirty| {
            u32::from_le_bytes([mesh_flags[0], world_dirty, mesh_flags[2], mesh_flags[3]])
        };
        assert_eq!(mesh_flags(dirty), word("mesh_flags_at_copy"));
        assert_eq!(mesh_flags(host.mesh_dirty), word("mesh_flags_after"));
        assert_eq!(mxcsr, word("mxcsr_after"));
        // Post callbacks outside the mesh branch can change the caller's SW.
        let changes: Vec<_> = old_world
            .iter()
            .zip(scene.world)
            .filter(|(old, new)| **old != *new)
            .collect();
        signed_zero_only |=
            !changes.is_empty() && changes.iter().all(|(old, new)| **old ^ *new == 0x8000_0000);
        rows += 1;
    }
    assert!(rows > 0 && signed_zero_only);
    eprintln!("matched {rows} live setter matrices and mesh publications");
}
