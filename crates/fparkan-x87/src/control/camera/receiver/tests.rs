use super::*;
use std::{path::PathBuf, process::Command};

const WRAPPER: u32 = 0x1010_1010;
const OTHER_WRAPPER: u32 = 0x1111_1111;
const CAMERA: u32 = 0x2020_2020;
const OTHER_CAMERA: u32 = 0x2121_2121;
const THIRD_CAMERA: u32 = 0x2222_2222;
const OWNER: u32 = 0x3030_3030;
const MESH: u32 = 0x4040_4040;
const SCENE: u32 = 0x5050_5050;
const OTHER_SCENE: u32 = 0x5151_5151;
const REQUEST: usize = 392;
const RESPONSE: usize = 1008;

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn words<const N: usize>(bytes: &[u8], offset: usize) -> [u32; N] {
    std::array::from_fn(|i| word(bytes, offset + 4 * i))
}

fn put_words(bytes: &mut [u8], offset: usize, values: &[u32]) {
    for (i, &value) in values.iter().enumerate() {
        put(bytes, offset + 4 * i, value);
    }
}

fn optional<T>(value: u32, make: impl FnOnce(u32) -> T) -> Option<T> {
    (value != 0).then(|| make(value))
}

fn receiver(image: &[u8]) -> CameraReceiver {
    CameraReceiver {
        phase: words(image, 0x94),
        ready: image[0x2c],
        motion: CameraMotion {
            time_origin: word(image, 0xa0),
            power: word(image, 0xa4),
            frequency: word(image, 0xa8),
            transition_seconds: word(image, 0xac),
            target: words(image, 0xb0),
            offset: words(image, 0xbc),
            previous: words(image, 0xc8),
            transitioning: image[0xd4],
        },
        wrapper: optional(word(image, 0x38), CameraWrapper),
        interface: optional(word(image, 0xd8), CameraInterface),
    }
}

fn store_receiver(image: &mut [u8], receiver: &CameraReceiver) {
    put_words(image, 0x94, &receiver.phase);
    image[0x2c] = receiver.ready;
    let motion = receiver.motion;
    put_words(
        image,
        0xa0,
        &[
            motion.time_origin,
            motion.power,
            motion.frequency,
            motion.transition_seconds,
        ],
    );
    put_words(image, 0xb0, &motion.target);
    put_words(image, 0xbc, &motion.offset);
    put_words(image, 0xc8, &motion.previous);
    image[0xd4] = motion.transitioning;
    put(image, 0x38, receiver.wrapper.map_or(0, |token| token.0));
    put(image, 0xd8, receiver.interface.map_or(0, |token| token.0));
}

struct Host {
    kind: u32,
    suspended: u8,
    scene: u32,
    create_ok: bool,
    query_eax: u32,
    setter_eax: u32,
    mutations: u32,
    mutation_value: u32,
    projection: [u32; 8],
    flags: [u32; 3],
    events: [[u32; 14]; 12],
    count: usize,
}

impl Host {
    fn event(&mut self, code: u32, payload: &[u32], context: &CameraReceiverContext<'_>) {
        assert!(payload.len() <= 9);
        let event = &mut self.events[self.count];
        self.count += 1;
        event[0] = code;
        event[1..1 + payload.len()].copy_from_slice(payload);
        event[10] = context.receiver.wrapper.map_or(0, |token| token.0);
        event[11] = context.receiver.interface.map_or(0, |token| token.0);
        event[12] = *context.dirty;
        event[13] = *context.mode;
    }
}

impl CameraReceiverHost for Host {
    fn scene(&mut self) -> Option<CameraScene> {
        Some(CameraScene(self.scene))
    }

    fn distribution_suspended(&mut self) -> u8 {
        self.suspended
    }

    fn scene_kind(&mut self, scene: CameraScene, context: &mut CameraReceiverContext<'_>) -> u32 {
        self.event(1, &[scene.0], context);
        if self.mutations & 1 != 0 {
            context.receiver.wrapper = None;
        }
        if self.mutations & 2 != 0 {
            self.suspended = self.mutation_value as u8;
        }
        if self.mutations & 4 != 0 {
            self.scene = OTHER_SCENE;
        }
        self.kind
    }

    fn create(
        &mut self,
        args: CameraCreation,
        context: &mut CameraReceiverContext<'_>,
    ) -> Option<CameraWrapper> {
        let mut identity = [0; 16];
        initialize_camera_matrix_24110(&mut identity);
        assert_eq!(args.matrix, identity);
        self.event(
            2,
            &[
                args.object_type,
                args.argument_a,
                args.argument_b,
                args.scene.0,
                args.index,
                args.flags,
            ],
            context,
        );
        self.create_ok.then_some(CameraWrapper(WRAPPER))
    }

    fn delete(
        &mut self,
        wrapper: Option<CameraWrapper>,
        flags: u32,
        context: &mut CameraReceiverContext<'_>,
    ) -> u32 {
        self.event(3, &[wrapper.map_or(0, |token| token.0), flags], context);
        0xadca_fe55
    }

    fn query(
        &mut self,
        wrapper: CameraWrapper,
        iid: u32,
        context: &mut CameraReceiverContext<'_>,
    ) -> CameraQuery {
        self.event(4, &[wrapper.0, iid], context);
        if self.mutations & 8 != 0 {
            context.coefficients[2] = self.mutation_value;
        }
        CameraQuery {
            eax: self.query_eax,
            output: Some(Some(CameraInterface(CAMERA))),
        }
    }

    fn scalar(
        &mut self,
        camera: CameraInterface,
        value: u32,
        context: &mut CameraReceiverContext<'_>,
    ) {
        self.event(5, &[camera.0, value], context);
        if self.mutations & 16 != 0 {
            context.receiver.interface = Some(CameraInterface(OTHER_CAMERA));
        }
    }

    fn projection(
        &mut self,
        camera: CameraInterface,
        context: &mut CameraReceiverContext<'_>,
    ) -> [u32; 8] {
        self.event(6, &[camera.0], context);
        if self.mutations & 32 != 0 {
            context.receiver.interface = Some(CameraInterface(THIRD_CAMERA));
        }
        if self.mutations & 512 != 0 {
            context.coefficients[0] = self.mutation_value;
        }
        self.projection
    }

    fn set_projection(
        &mut self,
        camera: CameraInterface,
        value: [u32; 8],
        context: &mut CameraReceiverContext<'_>,
    ) {
        let mut payload = [0; 9];
        payload[0] = camera.0;
        payload[1..].copy_from_slice(&value);
        self.event(7, &payload, context);
        if self.mutations & 64 != 0 {
            context.receiver.interface = Some(CameraInterface(OTHER_CAMERA));
        }
    }

    fn mesh(&mut self) -> Option<u32> {
        Some(MESH)
    }

    fn add_camera(
        &mut self,
        mesh: u32,
        camera: CameraInterface,
        context: &mut CameraReceiverContext<'_>,
    ) -> u32 {
        self.event(8, &[mesh, camera.0], context);
        if self.mutations & 128 != 0 {
            self.suspended = 1;
        }
        0xaaaa_aaaa
    }

    fn remove_camera(
        &mut self,
        mesh: u32,
        camera: CameraInterface,
        context: &mut CameraReceiverContext<'_>,
    ) -> u32 {
        self.event(9, &[mesh, camera.0], context);
        if self.mutations & 256 != 0 {
            context.receiver.wrapper = Some(CameraWrapper(OTHER_WRAPPER));
        }
        0xbbbb_bbbb
    }

    fn flags(&mut self, camera: CameraInterface, context: &mut CameraReceiverContext<'_>) -> u32 {
        self.event(10, &[camera.0], context);
        self.flags[camera_index(camera)]
    }

    fn set_flags(
        &mut self,
        camera: CameraInterface,
        value: u32,
        context: &mut CameraReceiverContext<'_>,
    ) -> u32 {
        self.event(11, &[camera.0, value], context);
        self.flags[camera_index(camera)] = value;
        self.setter_eax
    }
}

fn camera_index(camera: CameraInterface) -> usize {
    match camera.0 {
        CAMERA => 0,
        OTHER_CAMERA => 1,
        THIRD_CAMERA => 2,
        _ => panic!("unexpected camera token"),
    }
}

fn evaluate(request: &[u8]) -> Vec<u8> {
    assert_eq!(request.len(), REQUEST);
    let operation = word(request, 0);
    let mut host = Host {
        kind: word(request, 4),
        suspended: word(request, 8) as u8,
        create_ok: word(request, 12) != 0,
        query_eax: word(request, 16),
        setter_eax: word(request, 20),
        mutations: word(request, 28),
        mutation_value: word(request, 32),
        scene: SCENE,
        projection: words(request, 260),
        flags: words(request, 292),
        events: [[0; 14]; 12],
        count: 0,
    };
    let mut image: [u8; 0xdc] = request[40..260].try_into().unwrap();
    let mut stack = X87Stack {
        status: word(request, 304) as u16,
        tags: word(request, 308) as u16,
        ..X87Stack::EMPTY
    };
    for (slot, raw) in stack.st.iter_mut().zip(request[312..].chunks_exact(10)) {
        slot.copy_from_slice(raw);
    }
    let mut eax = 0;
    if operation == 0 {
        initialize_camera_233d0(&mut image, 0x3c720, 0x3c528, 0x3c568);
    } else if operation == 3 {
        initialize_control_device_218b0((&mut image[..0x94]).try_into().unwrap(), 0x3c528, 0x3c568);
    } else {
        put(&mut image, 0, 0x3c720);
        put(&mut image, 0x18, 0x3c568);
        put(&mut image, 0x3c, OWNER);
        put(&mut image, 0x40, MESH);
        let mut receiver = receiver(&image);
        let mut mode = word(&image, 0x50);
        let mut dirty = word(&image, 0x34);
        let mut coefficients = words(&image, 0x54);
        let mut mxcsr = 0x1f80;
        let mut context = CameraReceiverContext {
            receiver: &mut receiver,
            mode: &mut mode,
            dirty: &mut dirty,
            coefficients: &mut coefficients,
            stack: &mut stack,
            mxcsr: &mut mxcsr,
        };
        match operation {
            1 => {
                let mut matrix = [0; 16];
                initialize_camera_matrix_24110(&mut matrix);
                register_camera_238b0(&mut context, &matrix, &mut host).unwrap();
            }
            2 => eax = set_camera_mode_23a00(&mut context, word(request, 24), &mut host).unwrap(),
            _ => panic!("unexpected operation"),
        }
        store_receiver(&mut image, &receiver);
        put(&mut image, 0x50, mode);
        put(&mut image, 0x34, dirty);
        put_words(&mut image, 0x54, &coefficients);
    }
    let mut result = vec![0; RESPONSE];
    put(&mut result, 0, eax);
    put(&mut result, 4, host.count as u32);
    for (i, event) in host.events.iter().enumerate() {
        put_words(&mut result, 8 + 56 * i, event);
    }
    put_words(&mut result, 680, &host.flags);
    put(&mut result, 692, u32::from(host.suspended));
    put(&mut result, 696, host.scene);
    result[700..920].copy_from_slice(&image);
    put(&mut result, 920, u32::from(stack.status));
    put(&mut result, 924, u32::from(stack.tags));
    result[928..].copy_from_slice(stack.st.as_flattened());
    result
}

fn run_packet(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let result = evaluate(&packet[..REQUEST]);
    packet[REQUEST..].copy_from_slice(&result);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_CAMERA_RECEIVER_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-camera-receiver.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn request(operation: u32, seed: u32) -> Vec<u8> {
    let mut packet = vec![0; REQUEST];
    let mut random = seed;
    for byte in &mut packet[40..260] {
        random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *byte = (random >> 24) as u8;
    }
    put(&mut packet, 0, operation);
    put(&mut packet, 4, 1);
    put(&mut packet, 8, 0);
    put(&mut packet, 12, 1);
    put(&mut packet, 16, 0x1234_5678);
    put(&mut packet, 20, 0x21de_4321);
    put(&mut packet, 24, 0x1000);
    put(&mut packet, 28, 0);
    put(&mut packet, 32, 0);
    put(&mut packet, 304, 0);
    put(&mut packet, 308, 0xffff);
    if operation == 1 || operation == 2 {
        put(&mut packet, 40 + 0x38, 0);
        put(&mut packet, 40 + 0xd8, 0);
    }
    packet
}

fn event_codes(result: &[u8]) -> Vec<u32> {
    (0..word(result, 4) as usize)
        .map(|i| word(result, 8 + i * 56))
        .collect()
}

#[test]
fn lifecycle_and_mode_contracts() {
    for fill in [0, 0xa5, 0x5a, 0xff] {
        let mut packet = request(0, 0);
        packet[40..260].fill(fill);
        let result = evaluate(&packet);
        assert_eq!(word(&result, 700), 0x3c720);
        assert_eq!(word(&result, 700 + 0x18), 0x3c568);
        assert_eq!(result[700 + 0x2c], 1);
        assert_eq!(&result[700 + 0x54..700 + 0x94], &[fill; 64]);
        assert_eq!(result[700 + 0xd5], fill);
        let mut base = request(3, 0);
        base[40..260].fill(fill);
        let result = evaluate(&base);
        assert_eq!(word(&result, 700), 0x3c528);
        assert_eq!(word(&result, 700 + 0x18), 0x3c568);
        assert_eq!(word(&result, 700 + 0x50), 0);
        assert_eq!(&result[700 + 0x94..920], &[fill; 0x48]);
    }
    let mut packet = request(1, 1);
    put(&mut packet, 8, 0x80);
    assert_eq!(event_codes(&evaluate(&packet)), [1]);
    put(&mut packet, 8, 0);
    put(&mut packet, 12, 0);
    assert_eq!(event_codes(&evaluate(&packet)), [1, 2]);
    put(&mut packet, 12, 1);
    assert_eq!(event_codes(&evaluate(&packet)), [1, 2, 4, 5, 6, 7, 8]);
    put(&mut packet, 28, 16 | 32 | 64 | 128 | 256);
    put(&mut packet, 32, 0x0000_0001);
    put(&mut packet, 40 + 0x54, 0x8000_0000);
    put(&mut packet, 40 + 0x58, 0x0000_0001);
    put(&mut packet, 40 + 0x5c, 0x7f81_2345);
    let result = evaluate(&packet);
    assert_eq!(event_codes(&result), [1, 2, 4, 5, 6, 7, 8, 9, 3]);
    assert_eq!(word(&result, 8 + 3 * 56 + 8), 0x7fc1_2345);
    assert_eq!(word(&result, 8 + 4 * 56 + 4), OTHER_CAMERA);
    assert_eq!(word(&result, 8 + 5 * 56 + 4), THIRD_CAMERA);
    assert_eq!(word(&result, 8 + 5 * 56 + 20), 0x8000_0000);
    assert_eq!(word(&result, 8 + 5 * 56 + 24), 0x0000_0001);
    assert_eq!(word(&result, 8 + 5 * 56 + 28), 0x7fc1_2345);
    assert_eq!(word(&result, 8 + 8 * 56 + 4), OTHER_WRAPPER);
    assert_eq!(word(&result, 920), 3);
    assert_eq!(word(&result, 924), 0xffff);
    assert_eq!(word(&result, 700 + 0x38), 0);
    assert_eq!(word(&result, 700 + 0xd8), 0);

    let mut mode = request(2, 2);
    put(&mut mode, 40 + 0x38, WRAPPER);
    put(&mut mode, 292, 0xa7c8_13de);
    for (command, flags, events, eax) in [
        (0x1000, 0xa7c8_13fe, vec![4, 10, 11], 0x21de_4321),
        (0x2000, 0xa7c8_13de, vec![4, 10, 11], 0x21de_4321),
        (0x4000, 0xa7c8_13fe, vec![4, 10, 11], 0x21de_4321),
        (0x11000, 0xa7c8_13de, vec![4, 10], 0xa7c8_13de),
    ] {
        put(&mut mode, 24, command);
        let result = evaluate(&mode);
        assert_eq!(event_codes(&result), events);
        assert_eq!(word(&result, 680), flags);
        assert_eq!(word(&result, 0), eax);
    }
    put(&mut mode, 8, 0x80);
    let result = evaluate(&mode);
    assert_eq!(word(&result, 0), WRAPPER);
    assert!(event_codes(&result).is_empty());
    let mut mode_word = 0x200;
    let mut dirty = 0x5110_12aa;
    assert_eq!(
        set_camera_word_21f30(&mut mode_word, &mut dirty, 0x200),
        0x200
    );
    assert_eq!(
        set_camera_word_21f30(&mut mode_word, &mut dirty, 0xf00e_0200),
        0x5111_12aa
    );
}

#[test]
#[ignore = "requires the x86 control-camera-receiver.exe and GOG DLLs"]
fn receiver_matches_native_boundaries() {
    let mut inputs = Vec::new();
    for fill in [0, 0xa5, 0x5a, 0xff] {
        let mut packet = request(0, 0);
        packet[40..260].fill(fill);
        inputs.push(packet);
        let mut packet = request(3, 0);
        packet[40..260].fill(fill);
        inputs.push(packet);
    }
    for kind in [0, 1, 3, 4, u32::MAX] {
        for suspended in [0, 1, 0x80, 0xff] {
            for wrapper in [0, WRAPPER] {
                for interface in [0, CAMERA] {
                    for create_ok in [0, 1] {
                        let mut packet = request(1, kind ^ suspended ^ wrapper ^ interface);
                        put(&mut packet, 4, kind);
                        put(&mut packet, 8, suspended);
                        put(&mut packet, 12, create_ok);
                        put(&mut packet, 40 + 0x38, wrapper);
                        put(&mut packet, 40 + 0xd8, interface);
                        inputs.push(packet);
                    }
                }
            }
        }
    }
    for command in [
        0,
        0x200,
        0xffff_0fff,
        0x1000,
        0x2000,
        0x4000,
        0xf000,
        0x11000,
        u32::MAX,
    ] {
        for suspended in [0, 0x80] {
            for wrapper in [0, WRAPPER] {
                for flags in [0, 0x20, 0x8000_0000, 0xffff_ffff] {
                    let mut packet = request(2, command ^ flags);
                    put(&mut packet, 8, suspended);
                    put(&mut packet, 24, command);
                    put(&mut packet, 40 + 0x38, wrapper);
                    put(&mut packet, 292, flags);
                    inputs.push(packet);
                }
            }
        }
    }
    for mutations in [
        0,
        1,
        2,
        4,
        8,
        16,
        32,
        64,
        128,
        256,
        512,
        16 | 32 | 64 | 128 | 256,
        511,
    ] {
        for special in [0, 0x8000_0000, 1, 0x007f_ffff, 0x7f81_2345, 0xffc5_4321] {
            let mut packet = request(1, special);
            put(&mut packet, 28, mutations);
            put(&mut packet, 32, special);
            put_words(&mut packet, 40 + 0x54, &[0x8000_0000, 1, special]);
            inputs.push(packet);
        }
    }
    let results = original(
        &inputs
            .iter()
            .map(|input| {
                let mut packet = input.clone();
                packet.resize(REQUEST + RESPONSE, 0);
                packet
            })
            .collect::<Vec<_>>(),
    );
    for (index, (input, (eax, expected))) in inputs.iter().zip(results).enumerate() {
        assert_eq!(eax, 0);
        assert_eq!(evaluate(input), expected[REQUEST..], "native case {index}");
    }
}

#[test]
#[ignore = "requires the x86 control-camera-receiver.exe and GOG DLLs"]
fn receiver_generated_matches_native() {
    use crate::property;
    use proptest::prelude::*;

    let strategy = (
        0_u32..4,
        any::<u32>(),
        prop::sample::select(vec![0, 1, 3, u32::MAX]),
        prop::sample::select(vec![0, 1, 0x80, 0xff]),
        any::<bool>(),
        prop::sample::select(vec![0, WRAPPER]),
        prop::sample::select(vec![0, CAMERA]),
        prop::sample::select(vec![0, 0x200, 0x1000, 0x2000, 0x4000, 0x11000, u32::MAX]),
        0_u32..1024,
        prop_oneof![3 => any::<u32>(), 2 => prop::sample::select(vec![0, 0x8000_0000, 1, 0x7f81_2345, 0xffc5_4321])],
    );
    property::compare(
        "Control.dll RVA 0x233d0/0x238b0/0x23a00",
        property::seed(0x238b0),
        1024,
        strategy,
        |(op, seed, kind, suspended, create, wrapper, interface, command, mutations, value)| {
            let mut packet = request(op, seed);
            put(&mut packet, 4, kind);
            put(&mut packet, 8, suspended);
            put(&mut packet, 12, u32::from(create));
            put(&mut packet, 24, command);
            put(&mut packet, 28, mutations);
            put(&mut packet, 32, value);
            if op == 1 || op == 2 {
                put(&mut packet, 40 + 0x38, wrapper);
                put(&mut packet, 40 + 0xd8, interface);
                put_words(&mut packet, 40 + 0x54, &[value, 0x8000_0000, value]);
            }
            packet.resize(REQUEST + RESPONSE, 0);
            packet
        },
        original,
        run_packet,
    );
}
