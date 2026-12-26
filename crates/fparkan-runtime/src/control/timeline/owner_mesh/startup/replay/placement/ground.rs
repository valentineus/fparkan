//! The first AutoDemo ground cast. The two captures are from different
//! processes. Compare their geometry, query and floating-point state at
//! the scene boundary, never the absolute pointers between processes.
use super::{Ground, GroundHit, GroundProbe, TerrainWorld, X87Stack};
use fparkan_msh as msh;
use fparkan_terrain::ray::trace::{DynamicFaceRows, LandscapeTraceError, LandscapeTraceState};
use fparkan_x87::{
    ngi32::driver::Heap,
    terrain::{
        landscape::children::{landscape_children_12200, LandscapeChildrenHost},
        world::ray::{cast_ray_171d0, RayChildren, RayHit, RayHost},
    },
};
use msh::animesh_scene::{setter::SceneArithmetic, sphere::mesh_sphere_14580};
use std::convert::Infallible;

#[path = "../../../../../../../../../tools/oracle/animesh_building_ray.rs"]
mod building;
use building::{record, stack as fpu, word, words, Building};

pub(super) fn input(key: &str) -> String {
    std::fs::read_to_string(std::env::var_os(key).expect(key)).expect("ground cast replay")
}

type Rows<'a> = Vec<Vec<&'a str>>;
fn rows(text: &str) -> Rows<'_> {
    text.lines()
        .map(|line| line.split('\t').collect())
        .collect()
}

pub(super) fn before_probe(text: &str, matrix: &[u32; 16], top: u32) -> X87Stack {
    let trace = rows(text);
    let pre = record(&trace, &["pre-ground"]);
    assert_eq!(pre.len(), 22);
    assert_eq!(words::<5>(&pre[..5]), [matrix[3], matrix[7], 1, 0, 0]);
    assert_eq!(words::<16>(&pre[5..21]), *matrix);
    assert_eq!(word(pre[21]), top);
    fpu(&trace, "pre-ground")
}

pub(super) fn cast(
    host: &Ground<'_>,
    request: &GroundProbe,
    hit: &mut GroundHit,
    stack: &mut X87Stack,
) -> u32 {
    let trace = rows(host.children);
    let building_text = input("FPARKAN_ANIMESH_COLLISION_REPLAY");
    let mesh = rows(&building_text);
    let model = |archive: &str, name: &[u8]| {
        &host
            .assets
            .models
            .iter()
            .find(|m| {
                m.source.archive.as_str().eq_ignore_ascii_case(archive)
                    && m.source.name.0.eq_ignore_ascii_case(name)
            })
            .unwrap_or_else(|| panic!("missing {archive} {}", String::from_utf8_lossy(name)))
            .validated
    };
    let models = [
        model("fortif.rlb", b"fr_l_plant.msh"),
        model("parts.rlb", b"u_all_def_a_01.msh"),
    ];
    let (building, _) = Building::new(&mesh, models);
    let [land, _, _, child] = words(&record(&trace, &["children", "1"]));
    let sphere = record(&trace, &["mesh-sphere"]);
    assert_eq!(sphere.len(), 35);
    assert_eq!(
        words::<16>(&sphere[11..27]),
        words(&record(&mesh, &["mesh"])[10..])
    );
    assert_eq!(fpu(&mesh, "pre"), fpu(&trace, "land"));
    assert_eq!(fpu(&mesh, "post"), fpu(&trace, "building"));
    let mut providers = Providers {
        trace: &trace,
        mesh: &mesh,
        world: host.terrain,
        building,
        land,
        child,
        provider: [word(record(&trace, &["primary-grid"])[1]), word(sphere[0])],
        visited: Vec::new(),
        published: None,
        mxcsr: host.capture.words("probe_fp")[3],
    };
    let value = cast_ray_171d0(
        &mut providers,
        host.terrain,
        stack,
        request.kind,
        &request.origin,
        &request.filter,
        &mut RayHit::new(&mut hit.prefix, &mut hit.tail),
    )
    .unwrap();
    assert_eq!(providers.visited, [land, child]);
    assert_eq!(*stack, fpu(&trace, "building"));
    value
}

struct Providers<'a> {
    trace: &'a Rows<'a>,
    mesh: &'a Rows<'a>,
    world: &'a TerrainWorld,
    building: Building<'a>,
    land: u32,
    child: u32,
    provider: [u32; 2],
    visited: Vec<u32>,
    published: Option<(u32, u32)>,
    mxcsr: u32,
}

// AutoMAP selects the retained static face list for the captured cell.
struct StaticRows;
impl DynamicFaceRows for StaticRows {
    fn count(&mut self, cell: u32) -> Result<i32, LandscapeTraceError> {
        Err(LandscapeTraceError::DynamicRow { rva: 0x150f5, cell })
    }
    fn ordinal(&mut self, cell: u32, index: u32) -> Result<u32, LandscapeTraceError> {
        Err(LandscapeTraceError::DynamicOrdinal {
            rva: 0x1510d,
            cell,
            index,
        })
    }
}

impl<'a> RayHost for Providers<'a> {
    type World = &'a TerrainWorld;
    type Scene = u32;
    type Provider = u32;
    type Children = u32;
    type Error = Infallible;
    fn first_landscape_79d0(
        &mut self,
        world: Self::World,
        _: &mut X87Stack,
    ) -> Result<Option<u32>, Infallible> {
        assert!(std::ptr::eq(world, self.world));
        Ok(Some(self.land))
    }
    fn scene_class(&mut self, scene: u32, _: &mut X87Stack) -> Result<u32, Infallible> {
        self.visited.push(scene);
        if scene == self.land {
            Ok(1)
        } else {
            assert_eq!(scene, self.child);
            Ok(3)
        }
    }
    fn query_provider(
        &mut self,
        scene: u32,
        iid: u32,
        out: &mut Option<u32>,
        _: &mut X87Stack,
    ) -> Result<u32, Infallible> {
        assert_eq!((iid, *out), (0x18, None));
        *out = Some(self.provider[usize::from(scene != self.land)]);
        Ok(1)
    }
    fn trace_provider(
        &mut self,
        provider: u32,
        mode: u32,
        origin: &[u32; 3],
        filter: &[u32; 8],
        hit: &mut RayHit<'_>,
        stack: &mut X87Stack,
    ) -> Result<u32, Infallible> {
        assert_eq!(*hit.prefix, [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX]);
        assert_eq!(*hit.tail, [None; 4]);
        if provider == self.provider[0] {
            let landscape = self.world.landscape_collision().unwrap();
            let grid = landscape
                .grid_source()
                .unwrap()
                .ray_grid(&mut X87Stack::EMPTY.clone())
                .unwrap();
            let stored = record(self.trace, &["primary-grid"]);
            assert_eq!(grid.origin, words(&stored[6..8]));
            assert_eq!(grid.step, words(&stored[8..10]));
            assert_eq!(grid.inverse, words(&stored[10..12]));
            assert_eq!(grid.counts, words(&stored[12..14]));
            let mut rows = StaticRows;
            let mut provider = landscape.ray_provider(
                LandscapeTraceState {
                    grid,
                    flags: 0x10,
                    scene_id: 0x1100_0000,
                    normal_scale: 0x3800_0100,
                },
                &mut rows,
            );
            let mut errno = 0;
            let result = provider
                .trace(stack, &mut errno, mode, origin, filter, hit)
                .unwrap();
            assert_eq!((result, errno), (1, 0));
            let expected = record(self.trace, &["primary-hit"]);
            assert_eq!(*hit.prefix, words(&expected[..5]));
            assert_eq!(*hit.tail, words::<4>(&expected[5..]).map(Some));
            assert_eq!(*stack, fpu(self.trace, "primary-provider"));
            Ok(result)
        } else {
            assert_eq!(provider, self.provider[1]);
            let result = self.building.trace(
                self.mesh,
                mode,
                origin,
                filter,
                hit,
                &mut SceneArithmetic {
                    stack,
                    mxcsr: &mut self.mxcsr,
                    cell: &mut 0,
                },
            );
            assert_eq!(*hit.tail, [None; 4]);
            Ok(result)
        }
    }
    fn children(
        &mut self,
        scene: u32,
        from: &[u32; 3],
        to: &[u32; 3],
        zero: u32,
        out: &mut RayChildren<u32, u32>,
        stack: &mut X87Stack,
    ) -> Result<u32, Infallible> {
        assert_eq!(*out, RayChildren::Scene(scene));
        let point = words::<7>(&record(self.trace, &["point"]));
        assert_eq!(&point[..3], from);
        assert_eq!(&point[3..6], to);
        assert_eq!(point[6], zero);
        if scene == self.child {
            // The delegated class-3 child query is a recorded boundary. A
            // zero count leaves the original output slot pointing at scene.
            let [receiver, count, list] = words(&record(self.trace, &["children", "2"]));
            assert_eq!((receiver, count, list), (scene, 0, scene));
            assert_eq!(*stack, fpu(self.trace, "building"));
            return Ok(count);
        }
        assert_eq!(scene, self.land);
        let (count, list, child) = self.land_children(point, stack);
        assert!(self.published.replace((list, child)).is_none());
        *out = RayChildren::List(list);
        Ok(count)
    }
    fn child_at(
        &mut self,
        children: RayChildren<u32, u32>,
        byte_offset: u32,
    ) -> Result<u32, Infallible> {
        let (list, child) = self.published.unwrap();
        assert_eq!((children, byte_offset), (RayChildren::List(list), 0));
        Ok(child)
    }
}

impl Providers<'_> {
    fn land_children(&mut self, point: [u32; 7], stack: &mut X87Stack) -> (u32, u32, u32) {
        let trace = self.trace;
        let row = record(trace, &["row"]);
        let ordinal = row[0].parse::<usize>().unwrap();
        let [rows, address, source, count, capacity, buffer, len, room, child] = words(&row[1..]);
        let [scene, receiver, grid_at, _, children] = words(&record(trace, &["primary-grid"])[..5]);
        assert_eq!(
            (scene, receiver, children),
            (self.land, self.provider[0], rows)
        );
        assert_eq!(
            (address, count, len, child),
            (rows + 12 * ordinal as u32, 1, 0, self.child)
        );
        let grid = words::<10>(&record(trace, &["grid"]));
        assert!((1..=4096).contains(&grid[9]) && (1..=4096).contains(&room));
        let land = scene - 4;
        // The call-local argument and output have no persistent identity.
        const POINT: u32 = 0x1000;
        const OUT: u32 = 0x1100;
        let mut heap = Heap::default();
        let mut descriptors = vec![0; 3 * grid[9] as usize];
        descriptors[ordinal * 3..ordinal * 3 + 3].copy_from_slice(&[source, count, capacity]);
        heap.blocks.insert(rows, descriptors);
        heap.blocks.insert(source, vec![child]);
        heap.blocks.insert(grid_at, grid.to_vec());
        heap.blocks.insert(POINT, point.to_vec());
        heap.blocks.insert(OUT, vec![scene]);
        heap.blocks.insert(buffer, vec![0xdead_cafe; room as usize]);
        heap.blocks.insert(land, vec![0; 0x7c18 / 4]);
        for (offset, value) in [
            (0x7b60, grid_at),
            (0x7b70, rows),
            (0x7c0c, buffer),
            (0x7c10, len),
            (0x7c14, room),
        ] {
            heap.set_word(land + offset, value, 0);
        }
        let result =
            landscape_children_12200(&mut heap, stack, &mut 0, land, POINT, OUT, self).unwrap();
        let list = heap.word(OUT, 0);
        assert_eq!(list, buffer);
        let selected = heap.word(list, 0);
        assert_eq!(
            [scene, result, list, selected],
            words(&record(trace, &["children", "1"]))
        );
        assert_eq!(heap.word(land + 0x7c10, 0), result);
        assert!(heap.blocks[&buffer][1..]
            .iter()
            .all(|&entry| entry == 0xdead_cafe));
        assert_eq!(*stack, fpu(trace, "land"));
        (result, list, selected)
    }
}

impl LandscapeChildrenHost for Providers<'_> {
    type Error = Infallible;
    fn query(
        &mut self,
        _: &mut Heap,
        stack: &mut X87Stack,
        _: &mut u32,
        child: u32,
        iid: u32,
        output: &mut Option<u32>,
    ) -> Result<u32, Infallible> {
        assert_eq!((child, iid, *output), (self.child, 0x18, None));
        assert_eq!(*stack, fpu(self.trace, "row"));
        *output = Some(self.provider[1]);
        Ok(1)
    }
    fn sphere(
        &mut self,
        _: &mut Heap,
        stack: &mut X87Stack,
        _: &mut u32,
        secondary: u32,
        mode: u32,
        output: &mut [u32; 4],
    ) -> Result<u32, Infallible> {
        let sphere = record(self.trace, &["mesh-sphere"]);
        assert_eq!(
            (secondary, mode, *output),
            (word(sphere[0]), word(sphere[4]), words(&sphere[27..31]))
        );
        assert_eq!(word(sphere[1]), word(sphere[2]) + 4);
        assert_eq!(*stack, fpu(self.trace, "mesh-sphere-before"));
        let result = mesh_sphere_14580(
            &words(&sphere[7..11]),
            &words(&sphere[11..27]),
            mode,
            output,
            stack,
        );
        assert_eq!(result, word(sphere[6]));
        assert_eq!(*output, words(&sphere[31..35]));
        assert_eq!(*stack, fpu(self.trace, "mesh-sphere-after"));
        assert_eq!(*stack, fpu(self.trace, "sphere"));
        Ok(result)
    }
    fn allocate(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        _: u32,
    ) -> Result<u32, Infallible> {
        panic!("unexpected row allocation")
    }
    fn release(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        _: u32,
    ) -> Result<(), Infallible> {
        panic!("unexpected buffer release")
    }
    fn scene_children(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        _: u32,
        _: u32,
    ) -> Result<u32, Infallible> {
        panic!("unexpected non-point query")
    }
    fn scene_matrix(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        _: u32,
        _: u32,
        _: &mut u32,
    ) -> Result<u32, Infallible> {
        panic!("unexpected fallback after IID 18 query")
    }
}
