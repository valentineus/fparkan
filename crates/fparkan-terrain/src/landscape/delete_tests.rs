use super::*;

struct Fixture {
    marker: u32,
    calls: u32,
    argument: u32,
    flag: u32,
    frees: u32,
}

impl Fixture {
    fn destroy(&mut self, scene: u32) {
        assert_eq!(self.calls, 0);
        self.calls += 1;
        self.argument = scene;
        self.marker = 0xf1058423;
    }

    fn delete(&mut self, base: u32) {
        assert_eq!(
            (base, self.calls, self.frees, self.marker),
            (0x3a840000, 1, 0, 0xf1058423)
        );
        self.frees += 1;
    }
}

#[test]
fn landscape_delete_matches_original() {
    assert_eq!(DELETE_VECTORS.lines().count(), 11);
    for (index, line) in DELETE_VECTORS.lines().enumerate() {
        let mut fields = line.split_whitespace();
        assert_eq!(fields.next(), Some("D"));
        let mut words = fields.map(|word| u32::from_str_radix(word, 16).unwrap());
        let [entry, flags, scene, calls, arg, flag, frees, eax, marker] =
            std::array::from_fn(|_| words.next().unwrap());
        assert!(words.next().is_none());

        let mut fixture = Fixture {
            marker: 0xfadef101,
            calls: 0,
            argument: 0,
            flag: 0,
            frees: 0,
        };
        let result = match entry {
            0 => delete_landscape_ffc0(
                &mut fixture,
                scene,
                flags,
                Fixture::destroy,
                Fixture::delete,
            ),
            1 => release_landscape_106b0(scene, |scene, flags| {
                delete_landscape_ffc0(
                    &mut fixture,
                    scene,
                    flags,
                    Fixture::destroy,
                    Fixture::delete,
                )
            }),
            2 => release_landscape_106b0(scene, |_, _| panic!("unexpected landscape delete call")),
            3 => release_landscape_106b0(scene, |arg, flag| {
                assert_eq!(fixture.calls, 0);
                fixture.calls += 1;
                fixture.argument = arg;
                fixture.flag = flag;
                0x12000064
            }),
            _ => panic!("unknown landscape entry {entry:#x}"),
        };
        assert_eq!(
            [
                fixture.calls,
                fixture.argument,
                fixture.flag,
                fixture.frees,
                result,
                fixture.marker
            ],
            [calls, arg, flag, frees, eax, marker],
            "landscape row {index}"
        );
    }
}

// Rows for Terrain.dll RVAs 0x106b0 and 0xffc0 from s7m22-teardown.log.
const DELETE_VECTORS: &str = r#"D 0 0 3a840004 1 3a840004 0 0 3a840000 f1058423
D 0 1 3a840004 1 3a840004 0 1 3a840000 f1058423
D 0 2 3a840004 1 3a840004 0 0 3a840000 f1058423
D 0 3 3a840004 1 3a840004 0 1 3a840000 f1058423
D 0 100 3a840004 1 3a840004 0 0 3a840000 f1058423
D 0 101 3a840004 1 3a840004 0 1 3a840000 f1058423
D 0 80000000 3a840004 1 3a840004 0 0 3a840000 f1058423
D 0 ffffffff 3a840004 1 3a840004 0 1 3a840000 f1058423
D 1 0 3a840004 1 3a840004 0 1 0 f1058423
D 2 0 4 0 0 0 0 0 fadef101
D 3 0 3a840004 1 3a840004 1 0 0 fadef101
"#;
