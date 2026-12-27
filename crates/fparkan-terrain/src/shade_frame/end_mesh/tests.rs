use super::*;
use crate::shade_frame::start_mesh::{start_mesh_28980, ShadeGlobals, StartMeshHost};

const SHADE: u32 = 0x1000_0000;
const VIEW: u32 = 0x2000_0000;
const TABLE: u32 = 0x3000_0000;
const METHOD: u32 = 0x1234_5678;

struct Fixture {
    heap: Heap,
    globals: ShadeGlobals,
    report: Option<Result<u32, &'static str>>,
    report_writes: bool,
    report_removes_shade: bool,
    reports: usize,
    queries: usize,
}

impl Fixture {
    fn new() -> Self {
        let mut heap = Heap::default();
        heap.blocks.insert(SHADE, vec![0xa5a5_a5a5; 0xd20 / 4]);
        heap.blocks.insert(VIEW, vec![TABLE]);
        heap.blocks.insert(TABLE, vec![METHOD]);
        heap.set_word(SHADE + 0xccc, 0, 0);
        Self {
            heap,
            globals: ShadeGlobals::default(),
            report: None,
            report_writes: false,
            report_removes_shade: false,
            reports: 0,
            queries: 0,
        }
    }
}

impl EndMeshHost for Fixture {
    type Error = &'static str;

    fn heap(&mut self) -> &mut Heap {
        &mut self.heap
    }

    fn report_4fe60(&mut self, module: u32, method: u32, message: u32) -> Result<u32, Self::Error> {
        assert_eq!(
            (module, method, message),
            (0x1006_a3fc, 0x1006_c0cc, 0x1006_ac4c)
        );
        self.reports += 1;
        if self.report_writes {
            self.heap.set_word(SHADE + 0xccc, 0xface_cafe, 0);
            self.heap.set_word(SHADE + 0xcd0, 0x9876_5432, 0);
        }
        if self.report_removes_shade {
            self.heap.blocks.remove(&SHADE);
        }
        self.report.take().expect("unexpected diagnostic")
    }
}

impl StartMeshHost for Fixture {
    type Error = &'static str;

    fn heap(&mut self) -> &mut Heap {
        &mut self.heap
    }

    fn globals(&mut self) -> &mut ShadeGlobals {
        &mut self.globals
    }

    fn report(&mut self, _: u32, _: u32, _: u32) -> Result<(), Self::Error> {
        panic!("unexpected start diagnostic")
    }

    fn query(
        &mut self,
        receiver: u32,
        method: u32,
        iid: u32,
        out: u32,
    ) -> Result<u32, Self::Error> {
        assert_eq!((receiver, method), (VIEW, METHOD));
        assert_eq!(out, SHADE + if iid == 1 { 0xcac } else { 0xcb4 });
        self.queries += 1;
        self.heap.set_word(out, iid + 0x100, 0);
        Ok(1)
    }
}

#[test]
fn start_end_start_uses_one_shade_and_shared_counter() {
    let mut host = Fixture::new();
    assert_eq!(start_mesh_28980(&mut host, SHADE, 0, VIEW, 3, 4, 0), Ok(1));
    let mut expected = host.heap.clone();
    expected.set_word(SHADE + 0xccc, 0, 0);
    assert_eq!(end_mesh_28a10(&mut host, SHADE), Ok(1));
    assert_eq!(host.heap, expected);
    assert_eq!(host.globals.mesh_render_count_71f98, 1);
    assert_eq!(start_mesh_28980(&mut host, SHADE, 0, VIEW, 5, 6, 0), Ok(2));
    assert_eq!(host.globals.mesh_render_count_71f98, 2);
    assert_eq!((host.queries, host.reports), (4, 0));
    assert_eq!(host.heap.word(SHADE + 0xccc, 0), 1);
    assert_eq!(host.heap.word(SHADE + 0xcb8, 0), 5);
    assert_eq!(host.heap.word(SHADE + 0xcbc, 0), 6);
}

#[test]
fn nonzero_flag_returns_all_bits_and_clears_only_the_flag() {
    for flag in [1, 0x8000_0000, u32::MAX] {
        let mut host = Fixture::new();
        host.heap.set_word(SHADE + 0xccc, flag, 0);
        let mut expected = host.heap.clone();
        expected.set_word(SHADE + 0xccc, 0, 0);
        assert_eq!(end_mesh_28a10(&mut host, SHADE), Ok(flag));
        assert_eq!(host.heap, expected);
        assert_eq!(host.globals, ShadeGlobals::default());
        assert_eq!(host.reports, 0);
    }
}

#[test]
fn returning_diagnostic_supplies_eax_and_flag_is_cleared_afterward() {
    let mut host = Fixture::new();
    host.report = Some(Ok(0xdead_beef));
    host.report_writes = true;
    let mut expected = host.heap.clone();
    expected.set_word(SHADE + 0xcd0, 0x9876_5432, 0);
    assert_eq!(end_mesh_28a10(&mut host, SHADE), Ok(0xdead_beef));
    assert_eq!(host.heap, expected);
    assert_eq!(host.reports, 1);
    assert_eq!(host.globals, ShadeGlobals::default());
}

#[test]
fn failed_diagnostic_and_faulting_operands_preserve_prior_effects() {
    let mut host = Fixture::new();
    host.report = Some(Err("diagnostic failed"));
    host.report_writes = true;
    let mut expected = host.heap.clone();
    expected.set_word(SHADE + 0xccc, 0xface_cafe, 0);
    expected.set_word(SHADE + 0xcd0, 0x9876_5432, 0);
    assert_eq!(
        end_mesh_28a10(&mut host, SHADE),
        Err(EndMeshError::Call {
            rva: 0x28a2e,
            error: "diagnostic failed"
        })
    );
    assert_eq!(host.heap, expected);

    let mut host = Fixture::new();
    host.report = Some(Ok(9));
    host.report_removes_shade = true;
    assert_eq!(
        end_mesh_28a10(&mut host, SHADE),
        Err(EndMeshError::Write {
            rva: 0x28a33,
            address: SHADE + 0xccc
        })
    );
    assert_eq!(host.reports, 1);
    assert!(!host.heap.blocks.contains_key(&SHADE));
    assert_eq!(
        end_mesh_28a10(&mut host, SHADE),
        Err(EndMeshError::Read {
            rva: 0x28a15,
            address: SHADE + 0xccc
        })
    );
    assert_eq!(host.reports, 1);
}
