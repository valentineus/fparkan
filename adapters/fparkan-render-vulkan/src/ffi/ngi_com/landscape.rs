use fparkan_terrain::landscape::{
    delete_landscape_ffc0, query_landscape_106d0, release_landscape_106b0,
};
use fparkan_terrain::landscape_kind;
use fparkan_x87::ngi32::create::RENDERER_VTABLE;
use fparkan_x87::ngi32::driver::{delete_block, new_block};
use fparkan_x87::ngi32::resfile::{release_12060, LIBRARY_VTABLE};
use fparkan_x87::terrain::scene::{
    construct_548b0, delete_children_54980, destroy_54960, SceneNode,
};

use super::{Dx7, Ngi};

mod cells;
mod lists;
mod mesh;
mod names;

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
        stem: &[u8],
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

        let base = self.load_landscape_e860(dx7, stem, 0);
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
        let height = self.heap.word(base.wrapping_add(0x7cdc), 0xf340);
        eprintln!(
            "ngi32_coverage world3d_landscape queue={queue:08x} base={base:08x} scene={scene:08x} kind={kind:08x} height={height:08x} last={:08x}",
            self.components.last_795288
        );
        Ok(scene)
    }

    // Terrain.dll RVA 0xe860, LoadLandscape. Allocate the landscape owner.
    fn load_landscape_e860(&mut self, dx7: &mut Dx7, stem: &[u8], outer: u32) -> u32 {
        let this = new_block(&mut self.heap, dx7, 0x7d40, 0xe865);
        if this == 0 {
            return 0;
        }
        self.construct_landscape_e8a0(dx7, this, stem, outer)
    }

    // Terrain.dll RVA 0xe8a0, partial constructor @0xe8db..0xeb14,
    // resource names @0xeb1a..0xece3, renderer and sound @0xece4..0xed4c,
    // mesh and level @0xee54..0xf346, and cell arrays @0xfb00..0xfbfe.
    fn construct_landscape_e8a0(
        &mut self,
        dx7: &mut Dx7,
        this: u32,
        stem: &[u8],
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

        self.init_landscape_lists_e8e7(dx7, this);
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
        let names = self.landscape_names_eb1a(dx7, stem);
        self.bind_landscape_renderer_ece4(this);
        self.bind_landscape_sound_ed07(dx7, this);
        self.load_mesh_ee54(dx7, this, names);
        let library = self.heap.blocks[&this][0x7c28 / 4];
        let view = self.heap.blocks[&library][8 / 4];
        let grid = self.heap.blocks[&this][0x7b60 / 4];
        let words = &self.heap.blocks[&grid];
        let [x, y, total, dx, dy, invx, invy] =
            [0x1c, 0x20, 0x24, 0xc, 0x10, 0x14, 0x18].map(|offset| words[offset / 4]);
        let height = self.heap.blocks[&this][0x7cdc / 4];
        eprintln!(
            "ngi32_coverage terrain_mesh_new base={this:08x} library={library:08x} view={view:08x} grid={grid:08x} x={x:08x} y={y:08x} total={total:08x} dx={dx:08x} dy={dy:08x} invx={invx:08x} invy={invy:08x} height={height:08x}"
        );
        self.init_cells_fb00(dx7, this);
        let n = total;
        let [a, b, c] = [0x7b64, 0x7b70, 0x7b68].map(|offset| self.heap.blocks[&this][offset / 4]);
        let [[fa, la], [fb, lb], [fc, lc]] = [a, b, c].map(|ptr| {
            if ptr == 0 || (n as i32) <= 0 {
                [0; 2]
            } else {
                [
                    self.heap.word(ptr, 0xfbfe),
                    self.heap
                        .word(ptr.wrapping_add(n.wrapping_sub(1).wrapping_mul(12)), 0xfbfe),
                ]
            }
        });
        eprintln!(
            "ngi32_coverage terrain_cells_new base={this:08x} n={n:08x} a={a:08x} b={b:08x} c={c:08x} first={fa:08x}/{fb:08x}/{fc:08x} last={la:08x}/{lb:08x}/{lc:08x}"
        );
        this
    }

    // Terrain.dll RVA 0xe8a0 @0xece4..0xed07, keep the Ngi32 renderer.
    fn bind_landscape_renderer_ece4(&mut self, base: u32) -> u32 {
        let renderer = crate::ffi::ngi_startup::get_3d_render(&mut self.heap, &mut self.drivers);
        self.heap
            .set_word(base.wrapping_add(0x7c1c), renderer, 0xece9);
        assert_ne!(
            renderer, 0,
            "Terrain.dll RVA 0xed02: 0x4fe60 for missing renderer is not ported"
        );
        let scene = base.wrapping_add(4);
        let refs = self.heap.blocks[&renderer][1];
        eprintln!(
            "ngi32_coverage terrain_land_renderer_new scene={scene:08x} renderer={renderer:08x} refs={refs:08x}"
        );
        renderer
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

    // World3D.dll RVA 0x87e0 @0x8887..0x888e, one registered landscape
    // with a nonzero ID and no parent. The ID table, deferred deletion
    // and notification at 0x13b59c are outside this path.
    pub(in crate::ffi) fn delete_landscape_87e0(
        &mut self,
        dx7: &mut Dx7,
        scene: u32,
        flag: u32,
    ) -> u32 {
        assert_eq!(
            flag, 1,
            "World3D.dll RVA 0x87e0: unsupported landscape delete flag"
        );
        let queue = self.world_queue_79516c;
        assert!(
            queue != 0 && self.heap.mapped(queue) && self.heap.word(queue, 0x8883) == 0x10020a18,
            "World3D.dll RVA 0x8887: missing or invalid world queue"
        );
        let count = self.classes_3a758[3001];
        assert_eq!(
            count, 1,
            "World3D.dll RVA 0x6020: expected one landscape class entry"
        );
        assert!(
            scene != 0 && scene == self.classes_3a758[3002],
            "World3D.dll RVA 0x6020: unknown landscape scene {scene:#x}"
        );
        // World3D.dll RVA 0x5ea0 @0x6020..0x6047, remove the last class entry.
        self.classes_3a758[3001] = count.wrapping_sub(1);
        assert_eq!(
            self.heap.word(scene, 0x888a),
            0x10064474,
            "World3D.dll RVA 0x888a: invalid landscape scene vtable"
        );
        release_landscape_106b0(scene, |scene, flags| {
            assert_eq!(
                self.heap.word(scene, 0x106bc),
                0x10064474,
                "Terrain.dll RVA 0x106bc: invalid landscape scene vtable"
            );
            delete_landscape_ffc0(
                &mut (self, dx7),
                scene,
                flags,
                |ctx, scene| ctx.0.destroy_landscape_fff0(ctx.1, scene),
                |ctx, address| delete_block(&mut ctx.0.heap, ctx.1, address, 0xffd3),
            )
        })
    }

    // Terrain.dll RVA 0xfff0, partial landscape destruction: reflection camera,
    // children, renderer, sound, cell arrays @0x1011a..0x1018f, mesh,
    // lists @0x101e3..0x10255 and scene base.
    fn destroy_landscape_fff0(&mut self, dx7: &mut Dx7, scene: u32) {
        let base = scene.wrapping_sub(4);
        // The child loop takes EAX from the reflection deletion at 0x10075,
        // or zero on the branches at 0x10064/0x1006d.
        let eax = self.delete_reflection_10050(dx7);
        delete_children_54980(&mut self.heap, scene, eax, |_, _, _| {
            panic!("World3D.dll RVA 0x87e0: unsupported landscape child at Terrain.dll RVA 0x54993")
        });
        self.release_landscape_renderer_1007f(dx7, scene);
        let (group, result) = self.release_landscape_group_100b6(dx7, scene);
        self.destroy_cells_1011a(dx7, scene);
        let [a, b, c] = [0x7b64, 0x7b70, 0x7b68].map(|offset| self.heap.blocks[&base][offset / 4]);
        let [ma, mb, mc] = [a, b, c].map(|ptr| self.heap.mapped(ptr));
        eprintln!(
            "ngi32_coverage terrain_cells_free scene={scene:08x} a={a:08x} b={b:08x} c={c:08x} mapped={ma}/{mb}/{mc}"
        );
        let grid = self.heap.word(scene.wrapping_add(0x7b5c), 0x1018f);
        delete_block(&mut self.heap, dx7, grid, 0x10196);
        let library = self.heap.word(scene.wrapping_add(0x7c24), 0x101cd);
        assert_eq!(
            self.heap.word(library, 0x101d3),
            LIBRARY_VTABLE,
            "Terrain.dll RVA 0x101d3: invalid landscape mesh library vtable"
        );
        let refs = release_12060(&mut self.res_files, &mut self.heap, dx7, library);
        eprintln!(
            "ngi32_coverage terrain_mesh_free scene={scene:08x} library={library:08x} grid={grid:08x} refs={refs:08x} mapped={}",
            self.heap.mapped(grid)
        );
        self.release_landscape_sound_101d8(dx7, scene, group, result);
        self.destroy_landscape_lists_101e3(dx7, scene);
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
    }

    // Terrain.dll RVA 0xfff0 @0x1007f..0x10087, release the landscape's renderer.
    fn release_landscape_renderer_1007f(&mut self, dx7: &mut Dx7, scene: u32) -> u32 {
        let renderer = self.heap.word(scene.wrapping_add(0x7c18), 0x1007f);
        assert_eq!(
            self.heap.word(renderer, 0x10085),
            RENDERER_VTABLE,
            "Terrain.dll RVA 0x10085: invalid Ngi32 renderer vtable"
        );
        let refs = self.release_terrain_renderer(dx7, renderer);
        eprintln!(
            "ngi32_coverage terrain_land_renderer_free scene={scene:08x} renderer={renderer:08x} refs={refs:08x}"
        );
        refs
    }

    // World3D.dll @0x136b1..0x136c0, release the queue through slot +4 (0x5550).
    pub(in crate::ffi) fn close_world_queue_136b1(&mut self, dx7: &mut Dx7) {
        let queue = self.world_queue_79516c;
        if queue == 0 {
            return;
        }
        assert_eq!(
            self.classes_3a758[3001], 0,
            "World3D.dll RVA 0x136b1: landscape must be deleted before the queue"
        );
        let scene = self.classes_3a758[3002];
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
