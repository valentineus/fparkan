//! Projection at two external calls, Control +0x2800 and collision slot +0x64.
//! The effect arrays change outside the pose. These records are not a model
//! of their payload, the owner's predicates, or the external allocator.

use super::{HashMap, OwnerMesh, SceneArithmetic};

pub(super) struct Boundary(HashMap<String, Vec<Vec<u32>>>);

impl Boundary {
    pub(super) fn read() -> Self {
        let mut rows = HashMap::<String, Vec<Vec<u32>>>::new();
        for env in [
            "FPARKAN_CONTROL_ATTACHMENT_BOUNDARIES",
            "FPARKAN_CONTROL_ATTACHMENT_EFFECTS",
        ] {
            let data = std::fs::read_to_string(std::env::var_os(env).expect(env)).unwrap();
            for line in data.lines() {
                let mut fields = line.split('\t');
                let kind = fields.next().unwrap();
                rows.entry(kind.to_owned()).or_default().push(
                    fields
                        .map(|value| u32::from_str_radix(value, 16).unwrap())
                        .collect(),
                );
            }
        }
        Self(rows)
    }

    pub(super) fn entry(&self, name: &str) -> ([u32; 4], u32) {
        let [cw, sw, tw, mxcsr, cell] = self.row(name).try_into().unwrap();
        ([cw, sw, tw, mxcsr], cell)
    }

    fn row(&self, name: &str) -> &[u32] {
        let rows = &self.0[name];
        assert_eq!(rows.len(), 1, "{name}");
        &rows[0]
    }

    fn fp(arithmetic: &SceneArithmetic<'_>, expected: &[u32]) {
        assert_eq!(
            [
                0x007f,
                arithmetic.stack.status.into(),
                arithmetic.stack.tags.into(),
                *arithmetic.mxcsr
            ],
            expected
        );
    }

    pub(super) fn play_effects(
        &self,
        owner: &mut OwnerMesh,
        device_count: usize,
        arithmetic: &mut SceneArithmetic<'_>,
    ) {
        for (field, count, words) in [
            ("ACTIVE", 1, 40),
            ("POSE", 1, 48),
            ("MESH", 1, 24),
            ("NODE", 16, 58),
            ("PHYSICAL", 1, 3),
            ("TIMELINE", 1, 3),
            ("DEVICE", 6, 22),
            ("DESCRIPTOR", 6, 45),
            ("CELL", 1, 2),
        ] {
            let before = &self.0[&format!("EFFECT_IN_{field}")];
            let after = &self.0[&format!("EFFECT_OUT_{field}")];
            assert_eq!(before.len(), count, "{field}");
            assert!(before.iter().all(|row| row.len() == words), "{field}");
            assert_eq!(before, after, "external effect modified {field}");
        }
        let before = self.row("EFFECT_OWNER_BEFORE");
        assert_eq!(before, [0; 6]);
        assert_eq!(before, self.row("EFFECT_OWNER_AFTER"));
        Self::fp(arithmetic, self.row("EFFECT_IN_FP"));
        assert_eq!(
            *arithmetic.cell,
            self.row("EFFECT_IN_CELL")[1],
            "Ngi32 cell before +0x2800"
        );
        assert_eq!(self.row("EFFECT_IN_TIMELINE"), [0; 3]);
        assert_eq!(device_count, 6);
        assert_eq!(self.row("EFFECT_IN_PHYSICAL")[1] as usize, device_count);

        let view = owner.pose.view();
        let header = self.row("EFFECT_IN_MESH");
        assert_eq!(*view.root_world, header[..16]);
        let phase = &view.interpolation;
        assert_eq!(phase.phase_words.as_flattened(), &header[16..20]);
        assert_eq!([phase.alpha, phase.weight], header[20..22]);
        assert_eq!(
            [phase.dirty, *view.world_dirty],
            header[22].to_le_bytes()[..2]
        );
        let nodes = &self.0["EFFECT_IN_NODE"];
        assert_eq!(nodes.len(), view.matrices.len());
        for (index, row) in nodes.iter().enumerate() {
            let property = &view.properties[index];
            let cache = &view.caches[index];
            let matrix = &view.matrices[index];
            let phase = &view.phases[index];
            assert_eq!(index, row[0] as usize);
            assert_eq!(
                property.node_flags_54e0(cache),
                row[1],
                "node {index} flags"
            );
            assert_eq!(matrix.world, row[2..18], "node {index} world");
            assert_eq!(matrix.model, row[18..34], "node {index} model");
            assert_eq!(matrix.local, row[34..50], "node {index} local");
            assert_eq!(
                phase.phase_words.as_flattened(),
                &row[50..54],
                "node {index} phases"
            );
            assert_eq!(
                [
                    cache.valid,
                    property.hidden,
                    property.own_phases,
                    property.world_rotation
                ],
                row[54].to_le_bytes(),
                "node {index} state"
            );
            assert_eq!(
                [phase.alpha, phase.weight, matrix.sampled_phases[0]],
                row[55..],
                "node {index} sample"
            );
        }

        let before = self.row("EFFECT_IN_FX_MANAGER");
        let after = self.row("EFFECT_OUT_FX_MANAGER");
        assert_eq!((before.len(), after.len()), (19, 19));
        for (i, count) in [11, 11, 11, 10, 6].into_iter().enumerate() {
            let offset = i * 4;
            assert_eq!(before[offset], after[offset]);
            assert_ne!(before[offset + 1], after[offset + 1]);
            assert_eq!((before[offset + 2], after[offset + 2]), (3, count));
        }
        // Only this part of the external call's FP result is written back.
        let out = self.row("EFFECT_OUT_FP");
        arithmetic.stack.status = out[1].try_into().unwrap();
        Self::fp(arithmetic, out);
    }

    pub(super) fn check_publication(
        &self,
        prior: &[u32; 16],
        base: &[u32; 16],
        published: &[u32; 16],
    ) {
        let captured = self.row("EFFECT_OUT_POSE");
        assert_eq!(prior, &captured[..16]);
        assert_eq!(base, &captured[16..32]);
        assert_eq!(published, &captured[32..]);
    }

    pub(super) fn publish(&self, flags: u32, arithmetic: &SceneArithmetic<'_>) {
        let input = self.row("PUBLISH_IN");
        let output = self.row("PUBLISH_OUT");
        assert_ne!(input[0], 0);
        assert_eq!(input[1].checked_sub(0x3c2fc), Some(input[2] - 0x1f670));
        assert_eq!(flags, input[3]);
        use fparkan_x87::control::collision_object::{publish_flags_1f670, CollisionObjectFlags};
        let mut collision = CollisionObjectFlags::new();
        let saved = self.row("COLLISION_FLAGS");
        assert_eq!([flags, collision.word()], saved[..2]);
        let eax = publish_flags_1f670(&mut collision, flags);
        assert_eq!(collision.word(), saved[2]);
        assert_eq!([eax, input[0], flags], output[..3]);
        Self::fp(arithmetic, &input[4..]);
        Self::fp(arithmetic, &output[3..]);
    }
}
