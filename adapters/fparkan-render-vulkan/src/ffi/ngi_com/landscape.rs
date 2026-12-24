use fparkan_terrain::{landscape::query_landscape_106d0, landscape_kind};
use fparkan_x87::ngi32::driver::{delete_block, new_block};
use fparkan_x87::terrain::scene::{construct_548b0, destroy_54960, SceneNode};

use super::{Dx7, Ngi};

impl Ngi {
    // World3D.dll RVA 0x13e90, stdInitGame @0x13ec8..0x13ed8.
    pub(in crate::ffi) fn init_world_queue_13ec8(&mut self, dx7: &mut Dx7) -> Result<(), String> {
        let queue = self.create_queue_51f0(dx7);
        self.world_queue_79516c = queue;
        if queue == 0 {
            return Err("World3D.dll RVA 0x13ec8: could not create queue".into());
        }
        eprintln!(
            "ngi32_coverage world3d_queue queue={queue:08x} count={:08x} rows={:08x}",
            self.queue_count_7951d0,
            self.classes_3a758.len()
        );
        Ok(())
    }

    // World3D.dll RVA 0x51f0.
    fn create_queue_51f0(&mut self, dx7: &mut Dx7) -> u32 {
        if (self.queue_count_7951d0 as i32) > 0 {
            return self.queue_7951f0;
        }
        self.queue_count_7951d0 = self.queue_count_7951d0.wrapping_add(1);
        let this = new_block(&mut self.heap, dx7, 0x14, 0x520e);
        self.queue_7951f0 = if this != 0 {
            self.construct_queue_5250(this)
        } else {
            0
        };
        self.queue_7951f0
    }

    // World3D.dll RVA 0x5250, partial constructor: vtable and class rows,
    // @0x5258 and @0x537b..0x539c. The clocks, network and player groups
    // lie outside the present path.
    fn construct_queue_5250(&mut self, this: u32) -> u32 {
        self.heap.set_word(this, 0x10020a18, 0x5258);
        self.classes_3a758.resize(15 * 0xbb9, 0);
        self.classes_3a758.fill(0);
        self.heap.set_word(this.wrapping_add(4), 0, 0x539c);
        this
    }

    // World3D.dll RVA 0x7a50, landscape component (object 1, component 0).
    pub(in crate::ffi) fn register_landscape_7a50(
        &mut self,
        dx7: &mut Dx7,
        height: u32,
    ) -> Result<u32, String> {
        let rows = self
            .components
            .rows_666b8
            .get(..self.components.count_795284 as usize)
            .ok_or("World3D.dll RVA 0x7a91: component table out of bounds")?;
        let component = rows
            .iter()
            .find(|row| row[0] == 0)
            .ok_or("World3D.dll RVA 0x7a9e: landscape component missing")?;
        if component[3] != 0x026e0000 + 0xe860 {
            return Err("World3D.dll RVA 0x7bdc: unexpected landscape component".into());
        }

        let queue = self.world_queue_79516c;
        if queue == 0 || !self.heap.mapped(queue) || self.heap.word(queue, 0x55f0) != 0x10020a18 {
            return Err("World3D.dll RVA 0x55f0: missing or invalid queue".into());
        }
        let row = self
            .classes_3a758
            .get(3001..3003)
            .ok_or("World3D.dll RVA 0x55f0: missing landscape class row")?;
        if row[0] != 0 {
            return Err("World3D.dll RVA 0x55f0: landscape already registered".into());
        }

        let base = self.load_landscape_e860(dx7, height, 0);
        self.components.last_795288 = base;
        if base == 0 {
            return Err("World3D.dll RVA 0x7be9: could not load landscape".into());
        }
        assert_eq!(
            self.heap.word(base, 0x7bf9),
            0x100644d0,
            "World3D.dll RVA 0x7bf9: unexpected landscape vtable"
        );
        let mut scene = 0;
        query_landscape_106d0(&self.heap, base, 6, &mut scene);
        let kind = self.register_class_55f0(scene)?;
        eprintln!(
            "ngi32_coverage world3d_landscape queue={queue:08x} base={base:08x} scene={scene:08x} kind={kind:08x} height={height:08x} last={:08x}",
            self.components.last_795288
        );
        Ok(scene)
    }

    // Terrain.dll RVA 0xe860, LoadLandscape. Allocate the landscape owner.
    fn load_landscape_e860(&mut self, dx7: &mut Dx7, height: u32, outer: u32) -> u32 {
        let this = new_block(&mut self.heap, dx7, 0x7d40, 0xe865);
        if this == 0 {
            return 0;
        }
        self.construct_landscape_e8a0(dx7, this, height, outer)
    }

    // Terrain.dll RVA 0xe8a0, partial constructor @0xe8db..0xe8e2,
    // @0xead4..0xeb14, sound group @0xed07..0xed4c and @0xf2f7..0xf340.
    // The level word is from the loaded landscape data.
    fn construct_landscape_e8a0(
        &mut self,
        dx7: &mut Dx7,
        this: u32,
        height: u32,
        outer: u32,
    ) -> u32 {
        self.heap.set_word(this, 0x100645e0, 0xe8db);
        let scene = this.wrapping_add(4);
        let mut node: SceneNode = self.heap.blocks[&this][1..0x134 / 4].try_into().unwrap();
        construct_548b0(
            &mut node,
            scene,
            [outer, 0],
            &mut self.terrain_view.stack,
            |size| new_block(&mut self.heap, dx7, size, 0x548bc),
        );
        self.heap.blocks.get_mut(&this).unwrap()[1..0x134 / 4].copy_from_slice(&node);
        eprintln!(
            "ngi32_coverage terrain_scene_new owner={this:08x} scene={scene:08x} list={:08x} count={:08x} cap={:08x}",
            node[4], node[5], node[6]
        );

        for (offset, vtable) in [
            (0, 0x644d0),
            (4, 0x64474),
            (0x134, 0x64444),
            (0x138, 0x64404),
            (0x13c, 0x643d0),
            (0x140, 0x6437c),
            (0x144, 0x6436c),
        ] {
            self.heap
                .set_word(this.wrapping_add(offset), 0x10000000 + vtable, 0xead4);
        }
        self.heap.set_word(this.wrapping_add(0x274), outer, 0xeb14);
        self.bind_landscape_sound_ed07(dx7, this);
        self.heap
            .set_word(this.wrapping_add(0x7cdc), height, 0xf340);
        this
    }

    // World3D.dll RVA 0x55f0, partial registration @0x562a/0x5835
    // and @0x57ba..0x57f9 / 0x59af..0x59e8.
    fn register_class_55f0(&mut self, scene: u32) -> Result<u32, String> {
        if self.heap.word(scene, 0x562a) != 0x10064474 {
            return Err("World3D.dll RVA 0x562a: unexpected scene vtable".into());
        }
        let kind = landscape_kind();
        let k = kind.wrapping_mul(3001);
        let n = *self
            .classes_3a758
            .get(k as usize)
            .ok_or("World3D.dll RVA 0x57ea: class count out of bounds")?;
        let index = k.wrapping_add(1).wrapping_add(n);
        *self
            .classes_3a758
            .get_mut(index as usize)
            .ok_or("World3D.dll RVA 0x57ea: class entry out of bounds")? = scene;
        self.classes_3a758[k as usize] = n.wrapping_add(1);
        Ok(kind)
    }

    // World3D.dll @0x136b1..0x136c0, slot +4 (0x5550).
    // Partial destruction: remove the registered landscape, release its
    // sound group and reference, scene node list and owner, then the queue.
    pub(in crate::ffi) fn close_world_queue_136b1(&mut self, dx7: &mut Dx7) {
        let queue = self.world_queue_79516c;
        if queue == 0 {
            return;
        }
        let count = self.classes_3a758[3001];
        let scene = if count != 0 {
            assert_eq!(
                count, 1,
                "World3D.dll RVA 0x6020: multiple landscape class entries"
            );
            let scene = self.classes_3a758[3002];
            let base = scene.wrapping_sub(4);
            // World3D.dll @0x6047, remove the last class entry.
            self.classes_3a758[3001] = count.wrapping_sub(1);
            self.release_landscape_sound_100b6(dx7, scene);
            // Terrain.dll 0xfff0 @0x10266, destroy the scene node at +4.
            let mut node: SceneNode = self.heap.blocks[&base][1..0x134 / 4].try_into().unwrap();
            destroy_54960(&mut node, 0, |addr| {
                delete_block(&mut self.heap, dx7, addr, 0x5496e);
                1
            });
            self.heap.blocks.get_mut(&base).unwrap()[1..0x134 / 4].copy_from_slice(&node);
            eprintln!(
                "ngi32_coverage terrain_scene_free owner={base:08x} scene={scene:08x} list={:08x} vt={:08x} mapped={}",
                node[4],
                node[0],
                self.heap.mapped(node[4])
            );
            // Terrain.dll 0x106b0 -> 0xffc0 @0xffd3.
            delete_block(&mut self.heap, dx7, base, 0xffd3);
            scene
        } else {
            0
        };
        assert_eq!(
            self.heap.word(queue, 0x136b1),
            0x10020a18,
            "World3D.dll RVA 0x136b1: unexpected queue vtable"
        );
        self.release_queue_5550(dx7, queue);
        self.world_queue_79516c = 0;
        eprintln!(
            "ngi32_coverage world3d_queue_close queue={queue:08x} scene={scene:08x} count={:08x} saved={:08x} current={:08x}",
            self.queue_count_7951d0, self.queue_7951f0, self.world_queue_79516c
        );
    }

    // World3D.dll RVA 0x5550, partial release @0x5556 and @0x5584.
    // The objects referenced by +8 and +0xc are outside this path.
    fn release_queue_5550(&mut self, dx7: &mut Dx7, queue: u32) {
        self.queue_count_7951d0 = 0;
        delete_block(&mut self.heap, dx7, queue, 0x5584);
    }
}

#[cfg(test)]
mod tests;
