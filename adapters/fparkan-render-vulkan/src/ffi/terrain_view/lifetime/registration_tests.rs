//! Isolated scene registration for the World3D queue tests.

use super::{set_object_id_55250, CameraPair, Dx7, Ngi};
use fparkan_terrain::camera_kind;
use fparkan_world::registry::registration::register_object_55f0;

impl CameraPair {
    fn set_scene_id_55250(&mut self, scene: u32, id: u32) -> u32 {
        assert_eq!(
            scene, self.wrapper[2],
            "Terrain.dll RVA 0x55250: unknown camera scene"
        );
        set_object_id_55250(
            (&mut self.owner[1..0x134 / 4]).try_into().unwrap(),
            scene,
            id,
        )
    }
}

impl Ngi {
    // Exercise explicit world registration separately from viewport setup.
    pub(in crate::ffi) fn register_camera_7a50(
        &mut self,
        dx7: &mut Dx7,
        index: usize,
        game_ms: u32,
        clock_ms: u64,
    ) -> Result<(), String> {
        if index > 2 {
            return Err("World3D.dll RVA 0x7a50: invalid camera index".into());
        }
        let queue = self.world_queue_79516c;
        if queue == 0 || !self.heap.mapped(queue) || self.heap.word(queue, 0x55f0) != 0x10020a18 {
            return Err("World3D.dll RVA 0x55f0: missing or invalid queue".into());
        }
        let previous = self.components.last_795288;
        self.load_camera_7a50(dx7, index, game_ms)?;
        let pair = if index == 0 {
            &mut self.terrain_view.main
        } else {
            &mut self.terrain_view.instruments[index - 1]
        };
        let scene = pair.wrapper[2];
        let count_address = queue.wrapping_add(4);
        let mut count = self.heap.word(count_address, 0x5a14);
        let mut error = None;
        let eax = register_object_55f0(
            &mut self.groups_1554a8,
            &mut self.classes_3a758,
            &mut count,
            clock_ms,
            0,
            &[],
            scene,
            0,
            None,
            None,
            1,
            pair,
            |pair, scene| pair.scene_id_55240(scene),
            |pair, scene| {
                assert_eq!(scene, pair.wrapper[2]);
                camera_kind()
            },
            |pair, scene, id| pair.set_scene_id_55250(scene, id),
            |pair, scene, id, out| {
                assert_eq!(scene, pair.wrapper[2]);
                pair.query_owner(pair.owner_address, id, out)
            },
            |_, object, key, _| {
                panic!("World3D.dll RVA 0x56ce: unsupported property {key:#x} on {object:#x}")
            },
            |_, address| {
                panic!("World3D.dll RVA 0x56d8: unsupported property read at {address:#x}")
            },
            |_, _, fmt, _| panic!("World3D.dll RVA 0x55f0: unsupported format {fmt:#x}"),
            |_, message, _| {
                error = Some(message);
                0
            },
            |_, _, _, _, object, _| {
                panic!("World3D.dll RVA 0x5716: unsupported deletion of {object:#x}")
            },
        );
        if eax == 0 {
            self.release_camera_pair(dx7, index);
            self.components.last_795288 = previous;
            return Err(match error {
                Some(message) => format!(
                    "World3D.dll RVA 0x7e65: camera registration failed, message {message:#010x}"
                ),
                None => "World3D.dll RVA 0x7e65: camera registration failed".into(),
            });
        }
        self.heap.set_word(count_address, count, 0x5a19);
        self.game_ms_32a38 = game_ms;
        Ok(())
    }
}
