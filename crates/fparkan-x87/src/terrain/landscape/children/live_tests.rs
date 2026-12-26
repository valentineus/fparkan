use super::*;

fn fields<'a, const N: usize>(source: &'a str, prefix: &[&str]) -> [&'a str; N] {
    let mut entries = source.lines().filter_map(|line| {
        let mut values = line.split('\t');
        prefix
            .iter()
            .all(|&part| values.next() == Some(part))
            .then_some(values)
    });
    let values: Vec<_> = entries.next().expect("missing replay record").collect();
    assert!(
        entries.next().is_none(),
        "duplicate replay record: {prefix:?}"
    );
    values.try_into().expect("wrong number of replay fields")
}

fn hex(word: &str) -> u32 {
    assert_eq!(word.len(), 8);
    u32::from_str_radix(word, 16).unwrap()
}

fn fpu(source: &str, name: &str) -> X87Stack {
    let words = fields::<11>(source, &["fpu", name]);
    assert_eq!(hex(words[0]), 0x007f);
    X87Stack {
        status: u16::try_from(hex(words[1])).unwrap(),
        tags: u16::try_from(hex(words[2])).unwrap(),
        st: std::array::from_fn(|i| {
            let bytes = words[i + 3].as_bytes();
            assert_eq!(bytes.len(), 20);
            std::array::from_fn(|i| {
                u8::from_str_radix(std::str::from_utf8(&bytes[2 * i..2 * i + 2]).unwrap(), 16)
                    .unwrap()
            })
        }),
    }
}

fn equal_fpu(stack: &X87Stack, expected: &X87Stack) {
    assert_eq!(stack.status, expected.status, "status word");
    assert_eq!(stack.tags, expected.tags, "tag word");
    assert_eq!(stack.st, expected.st, "80 register bytes");
}

struct RecordedSphere {
    child: u32,
    secondary: u32,
    eax: u32,
    values: [u32; 4],
    before_query: X87Stack,
    after_sphere: X87Stack,
    calls: u8,
}

impl LandscapeChildrenHost for RecordedSphere {
    type Error = std::convert::Infallible;

    fn query(
        &mut self,
        _: &mut Heap,
        stack: &mut X87Stack,
        _: &mut u32,
        child: u32,
        iid: u32,
        output: &mut Option<u32>,
    ) -> Result<u32, Self::Error> {
        assert_eq!(
            (self.calls, child, iid, *output),
            (0, self.child, 0x18, None)
        );
        equal_fpu(stack, &self.before_query);
        self.calls = 1;
        *output = Some(self.secondary);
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
    ) -> Result<u32, Self::Error> {
        assert_eq!(
            (self.calls, secondary, mode, *output),
            (1, self.secondary, 2, [0; 4])
        );
        self.calls = 2;
        *output = self.values;
        *stack = self.after_sphere;
        Ok(self.eax)
    }

    fn allocate(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        _: u32,
    ) -> Result<u32, Self::Error> {
        panic!("the recorded list already had capacity")
    }

    fn release(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        _: u32,
    ) -> Result<(), Self::Error> {
        panic!("the recorded list reused its allocation")
    }

    fn scene_children(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        _: u32,
        _: u32,
    ) -> Result<u32, Self::Error> {
        panic!("the recorded request took the point branch")
    }

    fn scene_matrix(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        _: u32,
        _: u32,
        _: &mut u32,
    ) -> Result<u32, Self::Error> {
        panic!("the recorded request took the point branch")
    }
}

#[test]
#[ignore = "requires an AutoDemo capture normalized by tools/oracle/terrain_children_live.py"]
fn autodemo_point_query_matches_recorded_row_and_publication() {
    let path = std::env::var_os("FPARKAN_TERRAIN_CHILDREN_REPLAY")
        .expect("set FPARKAN_TERRAIN_CHILDREN_REPLAY to the provider4 TSV");
    let evidence = std::fs::read_to_string(path).unwrap();
    let [scene, expected_count, expected_list, expected_child] =
        fields::<4>(&evidence, &["children", "1"]).map(hex);
    let [ordinal, rows, row_address, backing, count, row_capacity, scratch, scratch_count, scratch_capacity, child] =
        fields::<10>(&evidence, &["row"]);
    let ordinal = ordinal.parse::<usize>().unwrap();
    let [rows, row_address, backing, count, row_capacity, scratch, scratch_count, scratch_capacity, child] =
        [
            rows,
            row_address,
            backing,
            count,
            row_capacity,
            scratch,
            scratch_count,
            scratch_capacity,
            child,
        ]
        .map(hex);
    let [row_offset, secondary, sphere_eax, sx, sy, sz, radius] =
        fields::<7>(&evidence, &["sphere"]).map(hex);
    assert_eq!(row_address, rows + 12 * ordinal as u32);
    assert_eq!(
        (row_offset, count, scratch_count, scratch),
        (0, 1, 0, expected_list)
    );
    let grid = fields::<10>(&evidence, &["grid"]).map(hex);
    let point = fields::<7>(&evidence, &["point"]).map(hex);
    let primary_hit = fields::<9>(&evidence, &["primary-hit"]).map(hex);
    assert!(ordinal < grid[9] as usize);
    assert!((1..=4096).contains(&grid[9]));
    assert!((1..=4096).contains(&scratch_capacity));

    // Only addresses that were absent from the capture are assigned test locations.
    const GRID: u32 = 0x1000;
    const POINT: u32 = 0x1100;
    const OUT: u32 = 0x1200;
    const UNTOUCHED: u32 = 0x0bad_00fe;
    let landscape = scene - 4;
    let mut heap = Heap::default();
    let mut headers = vec![0; grid[9] as usize * 3];
    headers[ordinal * 3..ordinal * 3 + 3].copy_from_slice(&[backing, count, row_capacity]);
    heap.blocks.insert(rows, headers);
    heap.blocks.insert(backing, vec![child]);
    heap.blocks.insert(GRID, grid.to_vec());
    heap.blocks.insert(POINT, point.to_vec());
    heap.blocks.insert(OUT, vec![scene]);
    heap.blocks
        .insert(scratch, vec![UNTOUCHED; scratch_capacity as usize]);
    heap.blocks.insert(landscape, vec![0; 0x7c18 / 4]);
    for (offset, value) in [
        (0x7b60, GRID),
        (0x7b70, rows),
        (0x7c0c, scratch),
        (0x7c10, scratch_count),
        (0x7c14, scratch_capacity),
    ] {
        heap.set_word(landscape + offset, value, 0);
    }

    let mut stack = fpu(&evidence, "primary-provider");
    // World +0x17292 compares the provider's squared distance to the initial limit.
    stack.fld_m32(primary_hit[8]);
    assert_eq!(stack.fcomp_m32(f32::MAX.to_bits()) & 0x0100, 0x0100);
    let mut host = RecordedSphere {
        child,
        secondary,
        eax: sphere_eax,
        values: [sx, sy, sz, radius],
        before_query: fpu(&evidence, "row"),
        after_sphere: fpu(&evidence, "sphere"),
        calls: 0,
    };
    let mut errno = 0;
    let result = landscape_children_12200(
        &mut heap, &mut stack, &mut errno, landscape, POINT, OUT, &mut host,
    )
    .unwrap();
    assert_eq!(host.calls, 2);
    assert_eq!((result, heap.word(OUT, 0)), (expected_count, expected_list));
    assert_eq!(heap.word(expected_list, 0), expected_child);
    assert!(heap.blocks[&scratch][1..]
        .iter()
        .all(|&word| word == UNTOUCHED));
    assert_eq!(heap.word(landscape + 0x7c10, 0), expected_count);
    assert_eq!(heap.word(landscape + 0x7c14, 0), scratch_capacity);
    equal_fpu(&stack, &fpu(&evidence, "land"));
}
