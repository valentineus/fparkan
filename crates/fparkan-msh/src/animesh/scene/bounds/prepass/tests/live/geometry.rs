use super::{
    decimal, dump, hex, one_record, option_ordinal, replay_path, replay_prepass, Node, Part,
    SceneArithmetic,
};
use crate::animesh::pose::matrix::NodeMatrixTable;
use crate::animesh::scene::geometry::{GeometryHost, GeometrySlot};
use crate::{decode_msh, node38_metadata, validate_msh, ModelAsset, MshError, NodeId};
use fparkan_nres::{decode, ReadProfile};
use std::{path::Path, sync::Arc};

#[test]
#[ignore = "requires the two local AutoDemo traces and licensed GOG MSH archives"]
fn autodemo_33_node_prepass_computes_geometry_from_licensed_slots() {
    replay_prepass(true);
}

pub(super) struct LiveGeometry {
    models: [ModelAsset; 4],
    stages: [i32; 33],
    pose_dirty: [u8; 2],
}

fn load_model(root: &Path, archive: &str, resource: &[u8]) -> ModelAsset {
    let library = decode(
        Arc::from(std::fs::read(root.join(archive)).unwrap()),
        ReadProfile::Compatible,
    )
    .unwrap();
    let payload = library
        .payload(library.find_bytes(resource).unwrap())
        .unwrap();
    let model = decode(Arc::from(payload), ReadProfile::Compatible).unwrap();
    validate_msh(&decode_msh(&model).unwrap()).unwrap()
}

impl LiveGeometry {
    pub(super) fn load(
        nodes: &[Node],
        parts: &mut [Part],
        root_state: &[u32; 20],
        flags: [u8; 7],
    ) -> Self {
        let root = std::env::var_os("FPARKAN_GOG_ROOT")
            .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
        let root = Path::new(&root);
        let models = [
            load_model(root, "bases.rlb", b"r_m_01.msh"),
            load_model(root, "turrets.rlb", b"o_tur_ma_02.msh"),
            load_model(root, "guns.rlb", b"o_gun_ma_01.msh"),
            load_model(root, "guns.rlb", b"o_gun_ma_09.msh"),
        ];
        let bytes = std::fs::read(replay_path("FPARKAN_ANIMESH_BOUNDS_COLD_REPLAY"))
            .expect("raw initial AutoDemo window-native.log");
        let cold = String::from_utf8_lossy(&bytes);
        let lines: Vec<_> = cold.lines().collect();
        let start = one_record(&lines, "INIT_8B30_IN index=1 ");
        let end = one_record(&lines, "INIT_8B30_IN index=2 ");
        assert!(end > start);
        let image = lines[..start]
            .iter()
            .rev()
            .find(|line| line.starts_with("INIT_MESH_IMAGE "))
            .unwrap();
        let first = one_record(&lines, "INIT_8B30_IN index=0 ");
        let mesh = hex(lines[start], "mesh");
        assert!(first < start);
        assert_eq!(hex(lines[first], "mesh"), mesh);
        assert_eq!(hex(lines[first], "caller"), hex(image, "base") + 0x951e);
        assert_eq!(hex(lines[start], "caller"), hex(image, "base") + 0x534e);
        let header = lines[start + 1];
        assert!(header.starts_with("INIT_MESH "));
        assert_eq!((hex(header, "mesh"), decimal(header, "count")), (mesh, 33));
        assert_eq!(dump::<20>(&lines[start + 2..], mesh + 0x154), *root_state);
        let first_node = one_record(&lines[start..end], "INIT_NODE ordinal=0");
        let flag_address = format!("{:08x}  ", mesh + 0x1f8);
        let flag_row = one_record(&lines[start..start + first_node], &flag_address);
        let [_, cold_flags, _, _] = dump(&lines[start + flag_row..], mesh + 0x1f8);
        let pose_dirty = [flags[0], flags[1]];
        assert_eq!(pose_dirty, cold_flags.to_le_bytes()[..2]);
        let snapshot = &lines[start..end];
        let mut cold_rows = snapshot
            .iter()
            .enumerate()
            .filter(|(_, line)| line.starts_with("INIT_NODE "));
        assert_eq!(nodes.len(), 33);
        let base = nodes[0].address;
        let stages = std::array::from_fn(|ordinal| {
            let (row, label) = cold_rows.next().unwrap();
            assert_eq!(decimal(label, "ordinal"), ordinal as u32);
            let saved = dump::<40>(
                &snapshot[row + 1..],
                hex(header, "rows") + ordinal as u32 * 0x130,
            );
            let node = &nodes[ordinal];
            assert_eq!(node.address, base + ordinal as u32 * 0x130);
            assert_eq!(
                (node.component, node.authored, node.parent),
                (saved[0], saved[2], option_ordinal(saved[6])),
                "node {ordinal}"
            );
            assert_eq!(node.model, saved[24..40], "node {ordinal} model");
            i32::try_from(saved[7]).unwrap()
        });
        assert!(cold_rows.next().is_none());
        assert_eq!(stages, [0; 33], "cold node stages");

        let geometry = Self {
            models,
            stages,
            pose_dirty,
        };
        for (part, component) in parts.iter_mut().zip([0, 7, 10, 12, 14, 16]) {
            assert_eq!(part.component, component);
            let source = geometry.model(component);
            let header = source.res2_bounds.as_ref().unwrap();
            let [x, y, z] = source.bounding_sphere_center.map(f32::to_bits);
            let sphere = [x, y, z, source.bounding_sphere_radius.to_bits()];
            assert_eq!((part.corners, part.sphere), (header.corners, sphere));
            part.corners = header.corners;
            part.sphere = sphere;
        }
        let mut present = 0;
        for (ordinal, node) in nodes.iter().enumerate() {
            let model = geometry.model(node.component);
            let authored = NodeId(node.authored);
            assert_eq!(
                node38_metadata(model, authored).unwrap().header_flags,
                node.flags
            );
            present += usize::from(
                model
                    .geometry_slot_124d0(authored, geometry.stages[ordinal])
                    .unwrap()
                    .is_some(),
            );
        }
        assert_eq!(present, 26);
        geometry
    }

    fn model(&self, component: u32) -> &ModelAsset {
        &self.models[match component {
            0 => 0,
            7 => 1,
            10 | 12 => 2,
            14 | 16 => 3,
            _ => panic!("unexpected component {component}"),
        }]
    }

    pub(super) fn check_clean_pose(&self) {
        // These are the guards read at 0x8b70 and 0x9018..0x902a. The
        // live entry is after the initial 0x8b30, with both guards clear.
        assert_eq!(self.pose_dirty, [0, 0]);
    }

    pub(super) fn host<'a>(&'a self, nodes: &'a [Node], scale: Option<[u32; 3]>) -> SlotHost<'a> {
        SlotHost {
            geometry: self,
            nodes,
            scale,
        }
    }
}

pub(super) struct SlotHost<'a> {
    geometry: &'a LiveGeometry,
    nodes: &'a [Node],
    scale: Option<[u32; 3]>,
}

impl GeometryHost for SlotHost<'_> {
    fn matrix_table(&self) -> NodeMatrixTable {
        NodeMatrixTable {
            base: self.nodes[0].address,
            count: self.nodes.len().try_into().unwrap(),
        }
    }

    fn refresh_pose(
        &mut self,
        _table: &mut NodeMatrixTable,
        _arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.geometry.check_clean_pose();
        Ok(())
    }

    fn matrix(&self, address: u32) -> Option<&[u32; 16]> {
        self.nodes
            .iter()
            .find(|node| node.address + 0x60 == address)
            .map(|node| &node.model)
    }

    fn slot(&self, node: u32) -> Result<Option<GeometrySlot>, MshError> {
        let ordinal = node as usize;
        let node = &self.nodes[ordinal];
        self.geometry
            .model(node.component)
            .geometry_slot_124d0(NodeId(node.authored), self.geometry.stages[ordinal])
            .map(|slot| slot.map(GeometrySlot::from))
    }

    fn scale(&self) -> Option<[u32; 3]> {
        self.scale
    }
}
