use super::*;
use crate::animesh::pose::sample::licensed_samples;
use std::path::PathBuf;

type Snapshot = (
    Vec<PoseMatrixNode>,
    Vec<RuntimeNodeProperties>,
    Vec<NodePosePhase>,
    Vec<PoseNodeCache>,
);

fn snapshot(mesh: &mut OwnedPoseMesh) -> Snapshot {
    let view = mesh.view();
    (
        view.matrices.to_vec(),
        view.properties.to_vec(),
        view.phases.to_vec(),
        view.caches.to_vec(),
    )
}

// Seed every mutable pose field while retaining the component/author identity
// needed to resolve the mount's source name.
fn seed_prefix(mesh: &mut OwnedPoseMesh) {
    let view = mesh.view();
    for (i, matrix) in view.matrices.iter_mut().enumerate() {
        let value = 0x3e000000 + i as u32;
        matrix.world.fill(value);
        matrix.model.fill(value ^ 0x80000000);
        matrix.local.fill(value ^ 0x01010101);
        matrix.world_quaternions = [[value; 4]; 2];
        matrix.sampled_phases = [value; 2];
        view.properties[i] = RuntimeNodeProperties {
            parent: view.properties[i].parent,
            flags_upper: [i as u8, 0x55, 0xaa],
            hidden: (i % 2) as u8,
            own_phases: 0x53,
            world_rotation: 0xa5,
            state: view.properties[i].state,
        };
        view.phases[i] = NodePosePhase {
            phase_words: [[value, !value], [value ^ 1, value ^ 2]],
            alpha: value ^ 3,
            weight: value ^ 4,
            metric_128: value ^ 5,
        };
        view.caches[i] = PoseNodeCache {
            flags: i as u8,
            valid: 0x53,
        };
    }
    view.interpolation.alpha = 0x3f123456;
    view.interpolation.weight = 0x3f654321;
    view.interpolation.dirty = 0;
    *view.world_dirty = 0;
}

#[test]
#[ignore = "requires FPARKAN_ANIMESH_POSE_ASSEMBLY_REPLAY and licensed AutoDemo MSH archives"]
fn autodemo_components_match_native_assembly() {
    let path = std::env::var_os("FPARKAN_ANIMESH_POSE_ASSEMBLY_REPLAY").unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    let records = |tag: &str| {
        text.lines()
            .filter_map(move |line| {
                let mut words = line.split_ascii_whitespace();
                (words.next() == Some(tag)).then(|| {
                    words
                        .map(|w| u32::from_str_radix(w, 16).unwrap())
                        .collect::<Vec<_>>()
                })
            })
            .collect::<Vec<_>>()
    };
    let components = records("C");
    let nodes = records("N");
    let templates = records("T");
    let order = records("O");
    assert_eq!(
        (components.len(), nodes.len(), templates.len(), order.len()),
        (6, 33, 5, 1)
    );
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let chassis = licensed_samples(&root, "bases.rlb", b"r_m_01.msh");
    let turret = licensed_samples(&root, "turrets.rlb", b"o_tur_ma_02.msh");
    let gun = licensed_samples(&root, "guns.rlb", b"o_gun_ma_01.msh");
    let barrel = licensed_samples(&root, "guns.rlb", b"o_gun_ma_09.msh");
    let sources = [
        (0, &chassis),
        (7, &turret),
        (10, &gun),
        (12, &gun),
        (14, &barrel),
        (16, &barrel),
    ];
    let source = |component| sources.iter().find(|(id, _)| *id == component).unwrap().1;
    let mounts = [0, 1, 20, 21, 22, 23];
    let mut cold = OwnedPoseMesh::new();
    let mut seeded = OwnedPoseMesh::new();
    for (step, (range, mount)) in components.iter().zip(mounts).enumerate() {
        let [component, first, end]: [u32; 3] = range.as_slice().try_into().unwrap();
        let model = source(component);
        assert_eq!(cold.view().matrices.len(), first as usize);
        let name = if step == 0 {
            None
        } else {
            let m = &cold.view().matrices[mount as usize];
            source(m.component)
                .node_names
                .as_ref()
                .and_then(|names| names[m.authored_node as usize].as_deref())
        };
        if step != 0 {
            seed_prefix(&mut seeded);
        }
        let prefix = snapshot(&mut seeded);
        cold.append_pose_0a460(model, component, mount, name)
            .unwrap();
        seeded
            .append_pose_0a460(model, component, mount, name)
            .unwrap();
        let after = snapshot(&mut seeded);
        assert_eq!(&after.0[..first as usize], prefix.0);
        assert_eq!(&after.1[..first as usize], prefix.1);
        assert_eq!(&after.2[..first as usize], prefix.2);
        assert_eq!(&after.3[..first as usize], prefix.3);
        let view = cold.view();
        assert_eq!(view.matrices.len(), end as usize);
        for i in first as usize..end as usize {
            let row = &nodes[i];
            assert_eq!(
                (row[0], row[1], row[3], row[7]),
                (
                    i as u32,
                    component,
                    view.matrices[i].authored_node,
                    view.properties[i].parent
                )
            );
            assert_eq!(view.matrices[i].component, component);
            assert_eq!(view.caches[i].flags & 1, row[6] as u8 & 1);
            assert_eq!(
                view.properties[i].flags_upper[2] & 1,
                (row[6] >> 24) as u8 & 1
            );
            if component != 0 {
                let t = templates.iter().find(|t| t[0] == component).unwrap();
                let mut raw = t[1..].to_vec();
                raw[2] = view.matrices[i].authored_node;
                raw[5] = u32::from_le_bytes([
                    view.caches[i].flags,
                    view.properties[i].flags_upper[0],
                    view.properties[i].flags_upper[1],
                    view.properties[i].flags_upper[2],
                ]);
                raw[6] = view.properties[i].parent;
                let (matrix, props, phase, cache) = native::projected(&raw, raw[2]);
                assert_eq!(
                    (
                        &view.matrices[i],
                        view.properties[i],
                        view.phases[i],
                        view.caches[i]
                    ),
                    (&matrix, props, phase, cache)
                );
            }
        }
    }
    let view = cold.view();
    assert_eq!(
        view.visible.active(),
        order[0].iter().map(|&n| n as usize).collect::<Vec<_>>()
    );
    let (matrix, props, phase, cache) = native::projected(&nodes[32][1..], nodes[32][3]);
    assert_eq!(
        (
            &view.matrices[32],
            view.properties[32],
            view.phases[32],
            view.caches[32]
        ),
        (&matrix, props, phase, cache)
    );
}
