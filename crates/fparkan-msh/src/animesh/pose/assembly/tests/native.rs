use super::*;
use std::{path::PathBuf, process::Command};

pub(super) fn projected(
    row: &[u32],
    author: u32,
) -> (
    PoseMatrixNode,
    RuntimeNodeProperties,
    NodePosePhase,
    PoseNodeCache,
) {
    let flags = row[0x14 / 4].to_le_bytes();
    let derived = row[0x110 / 4].to_le_bytes();
    let matrix = |offset: usize| row[offset / 4..offset / 4 + 16].try_into().unwrap();
    (
        PoseMatrixNode {
            component: row[0],
            authored_node: author,
            sampled_phases: row[0x11c / 4..0x124 / 4].try_into().unwrap(),
            local: matrix(0xa0),
            model: matrix(0x60),
            world: matrix(0x20),
            world_quaternions: [
                row[0xe0 / 4..0xf0 / 4].try_into().unwrap(),
                row[0xf0 / 4..0x100 / 4].try_into().unwrap(),
            ],
        },
        RuntimeNodeProperties {
            parent: row[0x18 / 4],
            flags_upper: [flags[1], flags[2], flags[3]],
            hidden: derived[1],
            own_phases: derived[2],
            world_rotation: derived[3],
            state: crate::animesh::node_state::MeshNodeState {
                visible_stage: row[0x1c / 4],
                type1_value_bits: row[0x124 / 4],
            },
        },
        NodePosePhase {
            phase_words: [
                row[0x100 / 4..0x108 / 4].try_into().unwrap(),
                row[0x108 / 4..0x110 / 4].try_into().unwrap(),
            ],
            alpha: row[0x114 / 4],
            weight: row[0x118 / 4],
            metric_128: row[0x128 / 4],
        },
        PoseNodeCache {
            flags: flags[0],
            valid: derived[0],
        },
    )
}

#[test]
#[ignore = "requires the x86 pose assembly oracle and GOG AniMesh.dll"]
fn constructors_match_original() {
    let exe = std::env::var_os("FPARKAN_ANIMESH_POSE_ASSEMBLY_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh_pose_assembly.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let output = Command::new(exe)
        .arg(root.join("AniMesh.dll"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "oracle failed: {:?}",
        output.status
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let mut lines = text.lines();
    let words = |line: &str, tag: &str| {
        let mut words = line.split_ascii_whitespace();
        assert_eq!(words.next(), Some(tag));
        words
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect::<Vec<_>>()
    };
    let mesh = words(lines.next().unwrap(), "M");
    assert_eq!(mesh.len(), 28);
    let mut owned = OwnedPoseMesh::new();
    let (enabled, scale) = owned.scale_words();
    let (view, extent) = owned.view_with_extent();
    let actual = [*extent, u32::from(enabled)]
        .into_iter()
        .chain(scale)
        .chain(*view.root_world)
        .chain(view.interpolation.phase_words.into_iter().flatten())
        .chain([
            view.interpolation.alpha,
            view.interpolation.weight,
            u32::from(view.interpolation.dirty) | (u32::from(*view.world_dirty) << 8),
        ])
        .collect::<Vec<_>>();
    assert_eq!(actual, mesh);
    for component in [0, 7, 16] {
        let row = words(lines.next().unwrap(), "T");
        assert_eq!(row.len(), 0x130 / 4);
        assert_eq!(
            (
                row[1],
                row[2],
                row[3],
                row[4],
                row[0x1c / 4],
                row[0x124 / 4],
                row[0x12c / 4]
            ),
            (0x12345678, 0xa5a5a5a5, 0xa5a5a5a5, 0x08000000, 0, ONE, 0x11223344)
        );
        assert_eq!(
            node_from_template(component, 0x12345678, 0, 0),
            projected(&row, 0x12345678)
        );
    }
    assert!(lines.next().is_none());
}
