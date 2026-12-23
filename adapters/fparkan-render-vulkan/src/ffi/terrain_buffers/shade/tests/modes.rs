use super::super::modes::{configure_27770, init_blend_2a620};
use super::*;
use fparkan_x87::ngi32::create::{renderer_mut, RENDERER_VTABLE};
use fparkan_x87::ngi32::driver::Heap;

const IDS: [u32; 13] = [0, 0, 4, 2, 3, 5, 1, 7, 2, 2, 3, 6, 9];
const REPLY: [u32; 13] = [
    1, 0x100, 0x80000000, 0xffffffff, 1, 0x80000001, 0x80, 0x100, 0x80000000, 1, 0x12340000,
    0xcccccccc, 0x80000000,
];
const FULL_SLOTS: [u32; 13] = [
    0x1400, 0x1400, 0x1404, 0x1402, 0x1403, 0x1405, 0x7c01, 0x7c07, 0x7c02, 0x7c02, 0x7c03, 0x7c06,
    0x7c09,
];

struct Fixture {
    heap: Heap,
    renderer: u32,
    calls: Vec<u32>,
    replies: [u32; 13],
    position: usize,
    diagnostics: u32,
    native: bool,
}

impl Fixture {
    fn new() -> Self {
        let (mut dx7, mut ngi) = started_textures();
        dx7.queue_news([P]);
        assert_eq!(new_block(&mut ngi.heap, &mut dx7, 0x1950, 0x2773e), P);
        Self {
            heap: ngi.heap,
            renderer: ngi.world_renderer,
            calls: Vec::new(),
            replies: [0; 13],
            position: 0,
            diagnostics: 0,
            native: false,
        }
    }

    fn reply(&mut self, renderer: u32, slot: u32, id: u32) -> u32 {
        let i = self.position;
        assert_eq!(renderer, self.renderer);
        assert_eq!(slot << 8 | id, FULL_SLOTS[i]);
        assert_eq!(id, IDS[i]);
        self.calls.push(slot << 8 | id);
        let expected = self.replies[i];
        let value = if self.native {
            let renderer = renderer_ref(&self.heap, renderer);
            if slot == 0x14 {
                blend_supported_7020(renderer, id)
            } else {
                technique_available_8940(renderer, id)
            }
        } else {
            expected
        };
        assert_eq!(value, expected, "renderer reply {i}");
        self.position += 1;
        value
    }

    fn report(&mut self, args: [u32; 3]) {
        let (tag, bit) = match args {
            [0x6a3fc, 0x6c17c, 0x6c1a8] => {
                assert_eq!(self.position, 1);
                (0xeeee0001, 1)
            }
            [0x6a3fc, 0x6bf10, 0x6bf3c] => {
                assert_eq!(self.position, 7);
                (0xeeee0002, 2)
            }
            _ => panic!("unexpected Terrain.dll 0x4fe60 arguments {args:08x?}"),
        };
        self.diagnostics |= bit;
        self.calls.push(tag);
    }

    fn check(
        &mut self,
        code: &str,
        mask: u32,
        eax: u32,
        diagnostics: u32,
        fields: &[u32; 21],
        calls: &[u32],
    ) {
        self.calls.clear();
        self.position = 0;
        self.diagnostics = 0;
        self.native = code == "N";
        let mut expected = vec![BACKGROUND; 1620];
        expected[0] = 0x10065108;
        expected[0xc9c / 4] = self.renderer;
        self.heap
            .blocks
            .get_mut(&P)
            .unwrap()
            .copy_from_slice(&expected);
        expected[0xbd8 / 4..=0xc0c / 4].copy_from_slice(&fields[..14]);
        expected[0x1918 / 4..=0x1930 / 4].copy_from_slice(&fields[14..]);

        let renderer = renderer_mut(&mut self.heap, self.renderer);
        *renderer = std::array::from_fn(|i| 0xcccc0000 + i as u32);
        renderer[0] = RENDERER_VTABLE;
        for (i, (id, reply)) in IDS.into_iter().zip(REPLY).enumerate() {
            if self.native {
                let (offset, bit) = if i < 6 { (0xf8, id) } else { (0x80, 6 + id) };
                renderer[offset / 4 + id as usize] = if mask & (1 << bit) != 0 { reply } else { 0 };
            } else {
                self.replies[i] = if mask & (1 << i) != 0 { reply } else { 0 };
            }
        }
        if self.native {
            for (i, id) in IDS.into_iter().enumerate() {
                let offset = if i < 6 { 0xf8 } else { 0x80 };
                let input = renderer[offset / 4 + id as usize];
                self.replies[i] = if i < 6 { input } else { u32::from(input != 0) };
            }
        }
        let before = *renderer;
        let renderer_address = self.renderer;
        let actual = if code == "B" {
            init_blend_2a620(
                self,
                |ctx| &mut ctx.heap,
                P,
                renderer_address,
                |ctx, r, id| ctx.reply(r, 0x14, id),
                |ctx, args| ctx.report(args),
            )
        } else {
            configure_27770(
                self,
                |ctx| &mut ctx.heap,
                P,
                0x87654321,
                |ctx, r, id| ctx.reply(r, 0x14, id),
                |ctx, r, id| ctx.reply(r, 0x7c, id),
                |ctx, args| ctx.report(args),
            )
        };
        assert_eq!(actual, eax, "{code} {mask:04x} EAX");
        assert_eq!(
            self.position,
            if code == "B" { 6 } else { 13 },
            "{code} {mask:04x} calls"
        );
        assert_eq!(
            self.diagnostics, diagnostics,
            "{code} {mask:04x} diagnostics"
        );
        assert_eq!(self.calls.as_slice(), calls, "{code} {mask:04x} order");
        let actual = &self.heap.blocks[&P];
        assert_eq!(actual.len(), expected.len());
        for (i, (&word, expected)) in actual.iter().zip(expected).enumerate() {
            assert_eq!(word, expected, "{code} {mask:04x} CShade+{:x}", i * 4);
        }
        for (i, (&word, expected)) in renderer_ref(&self.heap, self.renderer)
            .iter()
            .zip(before)
            .enumerate()
        {
            assert_eq!(word, expected, "{code} {mask:04x} renderer+{:x}", i * 4);
        }
    }

    fn check_line(&mut self, line: &str) -> (String, u32) {
        let (data, log) = line.split_once(':').expect("native mode vector separator");
        let mut words = data.split_whitespace();
        let code = words.next().unwrap();
        assert!(matches!(code, "A" | "B" | "N"));
        let mut hex = || u32::from_str_radix(words.next().unwrap(), 16).unwrap();
        let mask = hex();
        let eax = hex();
        let diagnostics = hex();
        let fields = std::array::from_fn(|_| hex());
        assert!(words.next().is_none());
        let calls: Vec<_> = log
            .split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        self.check(code, mask, eax, diagnostics, &fields, &calls);
        (code.into(), mask)
    }
}

// The 32 B rows with the initial capability bit clear, from s7j6c-modes.txt.
// That bit affects only the report, so the adjacent B row has the same table.
const BLEND_TABLES: [[u32; 5]; 32] = [
    [0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0],
    [0, 4, 4, 4, 4],
    [0, 4, 4, 4, 4],
    [0, 0, 2, 2, 2],
    [0, 0, 2, 2, 2],
    [0, 4, 2, 2, 2],
    [0, 4, 2, 2, 2],
    [0, 0, 0, 3, 3],
    [0, 0, 0, 3, 3],
    [0, 4, 4, 3, 3],
    [0, 4, 4, 3, 3],
    [0, 0, 2, 3, 3],
    [0, 0, 2, 3, 3],
    [0, 4, 2, 3, 3],
    [0, 4, 2, 3, 3],
    [0, 0, 0, 0, 5],
    [0, 0, 0, 0, 5],
    [0, 4, 4, 4, 5],
    [0, 4, 4, 4, 5],
    [0, 0, 2, 2, 5],
    [0, 0, 2, 2, 5],
    [0, 4, 2, 2, 5],
    [0, 4, 2, 2, 5],
    [0, 0, 0, 3, 5],
    [0, 0, 0, 3, 5],
    [0, 4, 4, 3, 5],
    [0, 4, 4, 3, 5],
    [0, 0, 2, 3, 5],
    [0, 0, 2, 3, 5],
    [0, 4, 2, 3, 5],
    [0, 4, 2, 3, 5],
];

#[test]
fn terrain_shade_blend_modes_match_all_native_b_vectors() {
    let mut fixture = Fixture::new();
    for (index, table) in BLEND_TABLES.into_iter().enumerate() {
        for supported in [false, true] {
            let mask = index as u32 * 2 + u32::from(supported);
            let eax = if mask & 0x20 == 0 { 0 } else { 0x80000001 };
            let diagnostics = u32::from(!supported);
            let mut fields = [BACKGROUND; 21];
            fields[9..14].copy_from_slice(&table);
            let mut calls = FULL_SLOTS[..6].to_vec();
            if !supported {
                calls.insert(1, 0xeeee0001);
            }
            fixture.check("B", mask, eax, diagnostics, &fields, &calls);
        }
    }
}

#[test]
fn terrain_shade_modes_match_saved_native_vectors() {
    let mut fixture = Fixture::new();
    let vectors = "B 0015 00000000 0 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000000 00000004 00000004 00000003 00000003 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d : 1400 1400 1404 1402 1403 1405
B 003e 80000001 1 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000000 00000004 00000002 00000003 00000005 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d : 1400 eeee0001 1400 1404 1402 1403 1405
A 0028 00000000 3 baadf000 baadf00d baadf00d 00000001 00000000 baadf00d 00000000 00000002 00000000 00000000 00000000 00000002 00000002 00000005 00000000 00000000 00000001 00000001 00000001 00000001 00000005 : 1400 eeee0001 1400 1404 1402 1403 1405 7c01 eeee0002 7c07 7c02 7c02 7c03 7c06 7c09
A 0155 00000004 0 baadf000 baadf00d baadf00d 00000001 00000004 baadf00d 00000004 00000003 00000004 00000000 00000004 00000004 00000003 00000003 00000000 00000000 00000001 00000001 00000002 00000001 00000003 : 1400 1400 1404 1402 1403 1405 7c01 7c07 7c02 7c02 7c03 7c06 7c09
A 0200 00000000 3 baadf000 baadf00d baadf00d 00000001 00000000 baadf00d 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000001 00000001 00000001 00000002 00000000 : 1400 eeee0001 1400 1404 1402 1403 1405 7c01 eeee0002 7c07 7c02 7c02 7c03 7c06 7c09
A 1a86 00000004 3 baadf001 00000009 00000004 00000007 00000004 baadf00d 00000004 00000004 00000004 00000000 00000004 00000004 00000004 00000004 00000000 cccccccc 00000007 00000001 00000001 00000002 00000004 : 1400 eeee0001 1400 1404 1402 1403 1405 7c01 eeee0002 7c07 7c02 7c02 7c03 7c06 7c09
A 1fff 00000004 0 baadf001 00000009 00000004 00000007 00000004 baadf00d 00000004 00000000 00000004 00000000 00000004 00000002 00000003 00000005 12340000 cccccccc 00000007 00000001 00000002 00000002 00000005 : 1400 1400 1404 1402 1403 1405 7c01 7c07 7c02 7c02 7c03 7c06 7c09
N 0000 00000000 3 baadf000 baadf00d baadf00d 00000001 00000000 baadf00d 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000001 00000001 00000001 00000001 00000000 : 1400 eeee0001 1400 1404 1402 1403 1405 7c01 eeee0002 7c07 7c02 7c02 7c03 7c06 7c09
N a3bd 00000004 0 baadf001 00000009 00000004 00000007 00000004 baadf00d 00000004 00000000 00000004 00000000 00000004 00000002 00000003 00000005 00000001 00000000 00000007 00000001 00000002 00000002 00000005 : 1400 1400 1404 1402 1403 1405 7c01 7c07 7c02 7c02 7c03 7c06 7c09
N b3bd 00000004 0 baadf001 00000009 00000004 00000007 00000004 baadf00d 00000004 00000000 00000004 00000000 00000004 00000002 00000003 00000005 00000001 00000001 00000007 00000001 00000002 00000002 00000005 : 1400 1400 1404 1402 1403 1405 7c01 7c07 7c02 7c02 7c03 7c06 7c09";
    for line in vectors.lines() {
        fixture.check_line(line);
    }
}

#[test]
#[ignore]
fn terrain_shade_modes_match_original() {
    let trace = std::env::var("FPARKAN_SHADE_MODES").expect("FPARKAN_SHADE_MODES");
    let text = std::fs::read_to_string(trace).unwrap();
    let mut fixture = Fixture::new();
    let mut blend = 0;
    let mut arbitrary = 0;
    let mut native = 0;
    let mut last_native = None;
    let mut lines = text.lines();
    // The footer reports native heap allocations/frees, not vector counts.
    assert_eq!(lines.next_back(), Some("OK 10272/10272"));
    for line in lines {
        let (code, mask) = fixture.check_line(line);
        match code.as_str() {
            "B" => {
                assert_eq!(mask, blend);
                blend += 1;
            }
            "A" => {
                assert_eq!(mask, arbitrary);
                arbitrary += 1;
            }
            "N" => {
                assert_eq!(mask & !0xb3bd, 0);
                if let Some(previous) = last_native {
                    assert!(mask > previous);
                }
                last_native = Some(mask);
                native += 1;
            }
            _ => unreachable!(),
        }
    }
    assert_eq!((blend, arbitrary, native), (64, 8192, 2048));
    eprintln!(
        "matched {blend} blend, {arbitrary} arbitrary and {native} native renderer mode vectors"
    );
}
