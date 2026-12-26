use super::*;
use fparkan_msh::node_property::{node_property_51f0, NodePropertyScratch, NodePropertySource};
use fparkan_msh::{
    animesh_pose::{PoseInterpolation, PoseNodeCache},
    change_node_flags_5500, count_component_nodes_57c0, first_component_node_5780,
    RuntimeNodeProperties, Slot, VisibleNodeTable,
};
use std::convert::Infallible;

// Request words match tools/oracle/control_node_visibility.cpp. The reply has
// 12 event slots, followed by the owner, mesh, scratch and x87 state.
const REQUEST: usize = 29;
const RESPONSE: usize = 341;
const STATE: usize = 301;
const UNUSED: u32 = 0xfeed_face;

#[derive(Debug)]
struct Fixture {
    q: [u32; REQUEST],
    totals: [u32; 4],
    rows: [u32; 2],
    nodes: [RuntimeNodeProperties; 2],
    caches: [PoseNodeCache; 2],
    pose: PoseInterpolation,
    visible: VisibleNodeTable,
    scratch: NodePropertyScratch,
    events: Vec<u32>,
    active: Vec<u32>,
}

fn base() -> [u32; REQUEST] {
    [
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0x4000_0000,
        0x4040_0000,
        0x40a0_0000,
        0x40e0_0000,
        0x4130_0000,
        0x4188_0000,
        0x4198_0000,
        0x4000_0000,
        0x4040_0000,
        0x4248_0000,
        0x428c_0000,
        0x447a_0000,
        0x44fa_0000,
        0x453b_8000,
        0x457a_0000,
        0x1122_3344,
        9,
        0xc2f6_0000,
    ]
}

fn pack_stack(out: &mut Vec<u32>, stack: &X87Stack) {
    out.push(u32::from(stack.status) | (u32::from(stack.tags) << 16));
    for reg in stack
        .st
        .iter()
        .flatten()
        .copied()
        .collect::<Vec<_>>()
        .chunks_exact(4)
    {
        out.push(u32::from_le_bytes(reg.try_into().unwrap()));
    }
}

impl Fixture {
    fn new(q: [u32; REQUEST]) -> Self {
        let flags = [q[4], q[5]];
        let nodes = flags.map(|f| {
            let bytes = f.to_le_bytes();
            RuntimeNodeProperties {
                parent: u32::MAX,
                flags_upper: [bytes[1], bytes[2], bytes[3]],
                hidden: ((f >> 2) & 1) as u8,
                own_phases: ((f >> 3) & 1) as u8,
                world_rotation: ((f >> 4) & 1) as u8,
                state: fparkan_msh::MeshNodeState::default(),
            }
        });
        let caches = flags.map(|f| PoseNodeCache {
            flags: f as u8,
            valid: 1,
        });
        let pose = PoseInterpolation {
            phase_words: [[0; 2]; 2],
            alpha: 0,
            weight: 0,
            dirty: 0,
        };
        let mut visible = VisibleNodeTable::default();
        visible.rebuild_visible_nodes_93c0([0, 0]).unwrap();
        visible
            .rebuild_visible_nodes_93c0(nodes.iter().map(|n| n.hidden))
            .unwrap();
        Self {
            q,
            totals: [q[22], q[23], q[24], q[25]],
            rows: [q[2], q[3]],
            nodes,
            caches,
            pose,
            visible,
            scratch: NodePropertyScratch::new(q[26], 0),
            events: Vec::new(),
            active: Vec::new(),
        }
    }

    fn event(&mut self, stack: &X87Stack, kind: u32, a: u32, b: u32, c: u32) {
        self.events.extend([kind, a, b, c]);
        pack_stack(&mut self.events, stack);
    }

    fn invoke(&mut self, stack: &mut X87Stack, ordinal: u32, show: u32) {
        self.active.push(ordinal);
        change_node_visibility_11920(self, stack, ordinal, show).unwrap();
        self.active.pop();
    }

    fn run(q: [u32; REQUEST]) -> Vec<u32> {
        let mut fixture = Self::new(q);
        let mut stack = X87Stack::EMPTY;
        fixture.invoke(&mut stack, q[0], q[1]);
        assert_eq!(fixture.events.len() % 25, 0);
        let count = fixture.events.len() / 25;
        assert!(count <= 12);
        let mut output = vec![0; RESPONSE];
        output[0] = count as u32;
        output[1..1 + count * 25].copy_from_slice(&fixture.events);
        let state = &mut output[STATE..];
        state[..4].copy_from_slice(&fixture.totals);
        state[4..6].copy_from_slice(&fixture.rows);
        for i in 0..2 {
            let node = fixture.nodes[i];
            state[6 + i] = u32::from_le_bytes([
                fixture.caches[i].flags,
                node.flags_upper[0],
                node.flags_upper[1],
                node.flags_upper[2],
            ]);
            state[8 + i] = u32::from_le_bytes([
                fixture.caches[i].valid,
                node.hidden,
                node.own_phases,
                node.world_rotation,
            ]);
        }
        state[10] = fixture.visible.active().len() as u32;
        state[11] = fixture.visible.capacity() as u32;
        state[12..16].fill(UNUSED);
        for (out, &ordinal) in state[12..16].iter_mut().zip(fixture.visible.active()) {
            *out = ordinal as u32;
        }
        state[16] = fixture.scratch.read(NodePropertyAddress::Geometry);
        state[17] = q[28];
        state[18] = u32::from(fixture.pose.dirty);
        let mut final_stack = Vec::new();
        pack_stack(&mut final_stack, &stack);
        state[19..].copy_from_slice(&final_stack);
        output
    }
}

impl NodeVisibilityContext for Fixture {
    type Error = Infallible;

    fn first_component_node(
        &mut self,
        stack: &mut X87Stack,
        component: u32,
    ) -> Result<u32, Self::Error> {
        let value =
            first_component_node_5780(&self.q[6..8], component).map_or(u32::MAX, |i| i as u32);
        self.event(stack, 1, component, value, 0);
        Ok(value)
    }

    fn count_component_nodes(
        &mut self,
        stack: &mut X87Stack,
        component: u32,
    ) -> Result<u32, Self::Error> {
        let value = count_component_nodes_57c0(&self.q[6..8], component) as u32;
        self.event(stack, 2, component, value, 0);
        Ok(value)
    }

    fn node_property(
        &mut self,
        stack: &mut X87Stack,
        ordinal: u32,
        selector: u32,
    ) -> Result<NodePropertyAddress, Self::Error> {
        let mut nodes = [0xff; 76];
        for i in 0..2 {
            nodes[i * 38 + 8..i * 38 + 10].copy_from_slice(&(i as u16).to_le_bytes());
            nodes[i * 38 + 18..i * 38 + 20].copy_from_slice(&((1 - i) as u16).to_le_bytes());
        }
        let slots = std::array::from_fn::<_, 2, _>(|i| Slot {
            tri_start: 0,
            tri_count: 0,
            batch_start: 0,
            batch_count: 0,
            aabb_min: [0.0; 3],
            aabb_max: [0.0; 3],
            sphere_center: [0.0; 3],
            sphere_radius: 0.0,
            opaque: [self.q[14 + i * 2], self.q[15 + i * 2], 0, 0, 0],
        });
        let source = NodePropertySource {
            flags_14: u32::from(self.caches[ordinal as usize].flags),
            link_18: 0,
            model_node: ordinal,
            current_stage: self.q[8 + ordinal as usize] as i32,
            scale: [self.q[11], self.q[12], self.q[13]],
            model_nodes: Some(&nodes),
            model_slots: &slots,
        };
        let mut out = None;
        assert!(node_property_51f0(stack, &mut self.scratch, source, selector, &mut out).unwrap());
        let address = out.unwrap();
        self.event(stack, 3, ordinal, selector, self.scratch.read(address));
        Ok(address)
    }

    fn read_property(&mut self, address: NodePropertyAddress) -> Result<u32, Self::Error> {
        Ok(self.scratch.read(address))
    }
    fn provider_flags(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        Ok(self.rows[ordinal as usize])
    }
    fn set_provider_flags(&mut self, ordinal: u32, flags: u32) -> Result<(), Self::Error> {
        self.rows[ordinal as usize] = flags;
        Ok(())
    }
    fn change_node_flags(
        &mut self,
        stack: &mut X87Stack,
        ordinal: u32,
        mode: u32,
        mask: u32,
    ) -> Result<(), Self::Error> {
        self.event(stack, 4, ordinal, mode, mask);
        change_node_flags_5500(
            &mut self.nodes,
            &mut self.caches,
            &mut self.pose,
            &mut self.visible,
            ordinal as usize,
            mode,
            mask,
        )
        .unwrap();
        if self.q[10] != 0 && self.active.len() == 1 && ordinal == 0 {
            self.invoke(stack, 1, 0);
        }
        Ok(())
    }
    fn provider_row_20(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        Ok(self.q[20 + ordinal as usize])
    }
    fn provider_mobility(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        Ok(self.q[18 + ordinal as usize])
    }
    fn total(&mut self, field: VisibilityTotal) -> Result<u32, Self::Error> {
        Ok(self.totals[field as usize])
    }
    fn set_total(&mut self, field: VisibilityTotal, bits: u32) -> Result<(), Self::Error> {
        self.totals[field as usize] = bits;
        Ok(())
    }
    fn recalculate_fca0(&mut self, stack: &mut X87Stack) -> Result<(), Self::Error> {
        self.event(stack, 5, *self.active.last().unwrap(), 0, 0);
        Ok(())
    }
}

fn vectors() -> Vec<[u32; REQUEST]> {
    let mut cases = vec![base(); 16];
    cases[1][2] = 0x20;
    cases[2][1] = 1;
    cases[2][2] = 0x20;
    cases[2][4] = 1;
    cases[3][1] = 1;
    cases[4][1] = 0x100;
    cases[5][1] = 0x101;
    cases[5][2] = 0x20;
    cases[5][4] = 1;
    cases[6][0] = 1;
    cases[7][0] = 1;
    cases[7][7] = 7;
    cases[8][6] = 7;
    cases[8][7] = 7;
    cases[9][0] = 1;
    cases[9][6] = 7;
    cases[9][1] = 1;
    cases[9][3] = 0x20;
    cases[9][5] = 1;
    cases[10][7] = 7;
    cases[10][10] = 1;
    cases[11][1] = 1;
    cases[11][2] = 0x20;
    cases[11][4] = 5;
    cases[12][8] = 1;
    cases[13][11] = 0x8000_0000;
    cases[14][1] = 1;
    cases[14][2] = 0x20;
    cases[14][4] = 1;
    cases[14][11] = 0x7fc1_2345;
    cases[14][12] = 0x7f81_2345;
    // AutoDemo w_m_wlk2, seq0, root 9 and EXTO 16. The owner words
    // are controlled; the slot words and scale are from the recorded meshes.
    cases[15][0] = 1;
    cases[15][7] = 7;
    cases[15][5] = 0x0100_0008;
    cases[15][11..14].copy_from_slice(&[0x3f80_0000; 3]);
    cases[15][14..18].copy_from_slice(&[0x40da_82ca, 0x4051_1a02, 0x41d1_ffd6, 0x4122_70df]);
    cases
}

#[test]
fn repeated_visibility_retains_owner_and_mesh_state() {
    let mut fixture = Fixture::new(base());
    let mut stack = X87Stack::EMPTY;
    let hidden = [670.0f32, 1670.0, 2950.0, 3390.0].map(f32::to_bits);
    let shown = [1000.0f32, 2000.0, 3000.0, 4000.0].map(f32::to_bits);
    for (show, expected, flag) in [
        (0, hidden, 0x20),
        (0, hidden, 0x20),
        (1, shown, 0),
        (1, shown, 0),
    ] {
        fixture.invoke(&mut stack, 0, show);
        assert_eq!(fixture.totals, expected);
        assert_eq!(fixture.rows[0], flag);
    }
    assert_eq!(fixture.visible.active(), &[0, 1]);
}

#[test]
fn alias_is_read_after_nested_visibility_returns() {
    let out = Fixture::run(vectors()[10]);
    assert_eq!(
        &out[STATE..STATE + 4],
        &[
            (-140.0f32).to_bits(),
            860.0f32.to_bits(),
            2880.0f32.to_bits(),
            2980.0f32.to_bits(),
        ]
    );
    let kinds: Vec<_> = out[1..1 + out[0] as usize * 25]
        .chunks_exact(25)
        .map(|e| e[0])
        .collect();
    assert_eq!(kinds, [1, 2, 3, 3, 4, 1, 2, 3, 3, 4, 5, 5]);
}

#[test]
fn duplicate_and_low_byte_requests_still_query_and_recalculate() {
    let cases = vectors();
    for i in [1, 3] {
        let out = Fixture::run(cases[i]);
        assert_eq!(out[0], 5);
        let kinds: Vec<_> = out[1..126].chunks_exact(25).map(|e| e[0]).collect();
        assert_eq!(kinds, [1, 2, 3, 3, 5]);
    }
    assert_eq!(Fixture::run(cases[0]), Fixture::run(cases[4]));
    assert_eq!(Fixture::run(cases[2]), Fixture::run(cases[5]));
}

fn packet(q: [u32; REQUEST]) -> Vec<u8> {
    let mut bytes: Vec<_> = q.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize((REQUEST + RESPONSE) * 4, 0);
    bytes
}

fn run_packet(packet: &mut [u8]) -> u32 {
    let q =
        std::array::from_fn(|i| u32::from_le_bytes(packet[i * 4..i * 4 + 4].try_into().unwrap()));
    for (out, word) in packet[REQUEST * 4..]
        .chunks_exact_mut(4)
        .zip(Fixture::run(q))
    {
        out.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    // The native loader validates AniMesh.dll and its dependencies.
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = std::process::Command::new(
        std::env::var_os("FPARKAN_CONTROL_NODE_VISIBILITY_ORACLE").expect("set native oracle path"),
    );
    command.arg(std::path::Path::new(&root).join("AniMesh.dll"));
    crate::oracle::standalone_results(command, REQUEST * 4, RESPONSE * 4, inputs)
}

#[test]
#[ignore = "requires the x86 GOG control_node_visibility oracle"]
fn native_vectors() {
    let inputs: Vec<_> = vectors().into_iter().map(packet).collect();
    let results = original(&inputs);
    for (case, (input, (ret, expected))) in inputs.iter().zip(results).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), ret);
        let first = actual.iter().zip(&expected).position(|(a, b)| a != b);
        assert_eq!(first, None, "case {case}, first differing byte {first:?}");
    }
}

#[test]
#[ignore = "requires the x86 GOG control_node_visibility oracle"]
fn native_class_three_recalculates_profile() {
    let mut q = base();
    q[27] = 3;
    let result = original(&[packet(q)]);
    let bytes = &result[0].1;
    let at = (REQUEST + STATE + 17) * 4;
    assert_eq!(
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()),
        2.0f32.to_bits()
    );
}

fn float_word() -> impl proptest::strategy::Strategy<Value = u32> {
    use proptest::prelude::*;
    prop_oneof![
        6 => any::<u32>(),
        1 => Just(0),
        1 => Just(0x8000_0000),
        1 => Just(0x0000_0001),
        1 => Just(0x7f80_0000),
        1 => Just(0xff80_0000),
        1 => Just(0x7fc1_2345),
        1 => Just(0x7f81_2345),
        3 => Just(0x3f80_0000),
    ]
}

fn cases_strategy() -> impl proptest::strategy::Strategy<Value = [u32; REQUEST]> {
    use proptest::prelude::*;
    (
        0u32..2,
        prop_oneof![Just(0), Just(1), Just(0x100), Just(0x101), any::<u32>()],
        prop::array::uniform2(any::<u32>()),
        prop::array::uniform2(any::<u32>()),
        prop::array::uniform2(0u32..3),
        prop::array::uniform2(0u32..2),
        any::<bool>(),
        prop::collection::vec(float_word(), 15),
    )
        .prop_map(
            |(target, show, rows, flags, components, stages, nested, words)| {
                let mut q = base();
                q[0] = target;
                q[1] = show;
                q[2..4].copy_from_slice(&rows);
                q[4..6].copy_from_slice(&flags);
                q[6..8].copy_from_slice(&components);
                q[8..10].copy_from_slice(&stages);
                q[10] = u32::from(nested);
                q[11..26].copy_from_slice(&words);
                q
            },
        )
}

#[test]
#[ignore = "requires the x86 GOG control_node_visibility oracle"]
fn native_properties() {
    crate::property::compare(
        "Control.dll RVA 0x11920",
        crate::property::seed(0x11920),
        1024,
        cases_strategy(),
        packet,
        original,
        run_packet,
    );
}
