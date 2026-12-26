//! The Effect manager owned by an AniMesh scene.

use fparkan_fx::manager::{
    create_fx_manager_140c0,
    startup::{activate_3d30, query_manager_outer_3ca0, ActivationHost},
    transforms::EffectArithmetic,
};
use fparkan_msh::MshError;
use fparkan_world::ObjectHandle;
use fparkan_x87::ngi32::driver::Heap;

/// A live AniMesh scene used as the receiver of Effect's interface queries.
#[derive(Clone, Copy)]
pub struct EffectSceneBinding {
    pub handle: ObjectHandle,
    pub address: u32,
}

/// The aliases to this manager are retained by scene +0x1e4 and Control +0x3c.
/// Its backing allocation belongs to the mission's single Effect heap.
pub struct OwnerMeshEffects {
    owner: ObjectHandle,
    query_scene: ObjectHandle,
    manager: u32,
}

impl OwnerMeshEffects {
    /// AniMesh.dll +0x33ba and +0x33cf. The constructor's scene argument is
    /// the live parent when present, or the receiving scene otherwise.
    pub fn create_at_load(
        heap: &mut Heap,
        owner: ObjectHandle,
        query_scene: EffectSceneBinding,
        effect_image: u32,
        allocate: impl FnOnce(&mut Heap, u32, u32) -> u32,
    ) -> Result<Self, MshError> {
        let outer =
            create_fx_manager_140c0(heap, 0, 0, query_scene.address, effect_image, allocate);
        if outer == 0 {
            return Err(MshError::InvalidGeometry(
                "AniMesh.dll RVA 0x33bf: CreateFxManager returned no manager".into(),
            ));
        }
        let mut manager = 0;
        let found = query_manager_outer_3ca0(outer, 0x13, |address, _| {
            manager = address;
            Ok(())
        })
        .map_err(|error| MshError::InvalidGeometry(error.to_string()))?;
        if found == 0 || manager == 0 {
            return Err(MshError::InvalidGeometry(
                "AniMesh.dll RVA 0x33cf: Effect interface 0x13 is absent".into(),
            ));
        }
        Ok(Self {
            owner,
            query_scene: query_scene.handle,
            manager,
        })
    }

    /// AniMesh.dll +0x1ace. Notify this scene's manager before Control +0x1b0d.
    pub fn activate(
        &self,
        heap: &mut Heap,
        ticks: u32,
        arithmetic: &mut EffectArithmetic<'_>,
        host: &mut impl ActivationHost,
    ) -> Result<u32, MshError> {
        activate_3d30(heap, self.manager, ticks, arithmetic, host)
            .map_err(|error| MshError::InvalidGeometry(error.to_string()))
    }

    /// The scene selected by the constructor, including its generation.
    pub fn query_scene(&self) -> ObjectHandle {
        self.query_scene
    }

    /// Resolve the alias used by the owning scene and its attached Control.
    pub fn manager_for(&self, owner: ObjectHandle) -> Option<u32> {
        (self.owner == owner).then_some(self.manager)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fparkan_fx::manager::{
        startup::{query_manager_primary_3cf0, ActivationImport},
        transforms::TransformError,
    };
    use fparkan_msh::animesh_scene::query::query_interface_1320;
    use fparkan_x87::X87Stack;

    #[derive(Default)]
    struct SceneServices {
        queries: Vec<(u32, u32)>,
        imports: Vec<ActivationImport>,
    }

    impl ActivationHost for SceneServices {
        fn query_interface(
            &mut self,
            heap: &mut Heap,
            arithmetic: &mut EffectArithmetic<'_>,
            receiver: u32,
            iid: u32,
            out: u32,
        ) -> Result<u32, TransformError> {
            if matches!(receiver, 0x6000 | 0x7000) {
                return query_manager_primary_3cf0(heap, receiver, iid, out, arithmetic, self);
            }
            assert!(matches!(receiver, 0x4000 | 0x5000));
            self.queries.push((receiver, iid));
            let mut address = 0;
            let result = query_interface_1320(
                0,
                iid,
                &mut address,
                |offset| Ok::<_, TransformError>(receiver + offset),
                |_, _, _| unreachable!("these fixture scenes have no parent"),
            )?;
            heap.try_store_u32(out, address)
                .map_err(|address| TransformError::Write {
                    rva: 0x1361,
                    address,
                })?;
            Ok(result)
        }

        fn import(
            &mut self,
            _: &mut Heap,
            _: &mut EffectArithmetic<'_>,
            import: ActivationImport,
        ) -> Result<u32, TransformError> {
            self.imports.push(import);
            Ok(match import {
                ActivationImport::TerrainShade => 0x9000,
                ActivationImport::WorldQueue => 0x9010,
                ActivationImport::TerrainWorld => 0x9020,
            })
        }
    }

    #[test]
    fn effect_manager_identity_belongs_to_the_loaded_scene_generation() {
        let mut heap = Heap::default();
        let first = ObjectHandle {
            slot: 7,
            generation: 2,
        };
        let next = ObjectHandle {
            slot: 7,
            generation: 3,
        };
        let parent = ObjectHandle {
            slot: 1,
            generation: 8,
        };
        let mut create = |owner, query_scene, scene_address, allocation| {
            OwnerMeshEffects::create_at_load(
                &mut heap,
                owner,
                EffectSceneBinding {
                    handle: query_scene,
                    address: scene_address,
                },
                0x1000_0000,
                |heap, bytes, rva| {
                    assert_eq!((bytes, rva), (0xb8, 0x140c5));
                    assert!(heap
                        .blocks
                        .insert(allocation, vec![0; bytes as usize / 4])
                        .is_none());
                    allocation
                },
            )
            .unwrap()
        };
        let original = create(first, parent, 0x4000, 0x6000);
        let replacement = create(next, next, 0x5000, 0x7000);

        assert_eq!(original.query_scene(), parent);
        assert_eq!(original.manager_for(first), Some(0x6000));
        assert_eq!(original.manager_for(next), None);
        assert_eq!(replacement.query_scene(), next);
        assert_eq!(replacement.manager_for(next), Some(0x7000));
        assert_eq!(replacement.manager_for(first), None);
        assert_eq!(heap.word(0x6008, 0x3af2), 0x4000);
        assert_eq!(heap.word(0x7008, 0x3af2), 0x5000);

        let mut host = SceneServices::default();
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        let mut cell = 0;
        let mut arithmetic = EffectArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        };
        assert_eq!(
            original
                .activate(&mut heap, 0, &mut arithmetic, &mut host)
                .unwrap(),
            0x9020
        );
        assert_eq!(
            host.queries,
            [6, 0xb, 0x18, 0xa, 0x16, 0xd, 0xe, 0x109].map(|iid| (0x4000, iid))
        );
        assert_eq!(
            host.imports,
            [
                ActivationImport::TerrainShade,
                ActivationImport::WorldQueue,
                ActivationImport::TerrainWorld,
            ]
        );
        assert_eq!(heap.word(0x600c, 0), 0x41b0);
        assert_eq!(heap.word(0x601c, 0), 0x41c4);
        assert_eq!(heap.word(0x702c, 0), 0);
        assert_eq!(
            replacement
                .activate(&mut heap, 0x0100_0001, &mut arithmetic, &mut host)
                .unwrap(),
            0
        );
        assert_eq!(heap.word(0x6038, 0), 0);
        assert_eq!(heap.word(0x7038, 0), 0x4b80_0000);
        assert_eq!((host.queries.len(), host.imports.len()), (8, 3));
    }
}
