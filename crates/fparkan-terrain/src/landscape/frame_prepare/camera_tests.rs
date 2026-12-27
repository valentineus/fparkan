use super::*;

const VIEW: u32 = 0x2000_0000;
const VIEW_TABLE: u32 = 0x2000_1000;
const CAMERA: u32 = 0x3000_0000;
const CAMERA_TABLE: u32 = 0x3000_1000;
const STACK: u32 = 0x4000_0000;
const IMAGE: u32 = 0x1000_0000;

struct Calls {
    heap: Heap,
    query_result: Result<u32, LightError>,
    query_before: u32,
    query_address: Option<*const u32>,
    query_output: Option<u32>,
    frustum_result: Result<u32, LightError>,
    queried: bool,
    called: bool,
}

impl Calls {
    fn new() -> Self {
        let mut heap = Heap::default();
        heap.blocks.insert(VIEW, vec![VIEW_TABLE]);
        heap.blocks.insert(VIEW_TABLE, vec![0x1004_d140]);
        heap.blocks.insert(CAMERA, vec![CAMERA_TABLE]);
        let mut table = vec![0; 0x50 / 4];
        table[0x4c / 4] = 0x1004_d9c0;
        heap.blocks.insert(CAMERA_TABLE, table);
        Self {
            heap,
            query_result: Ok(0),
            query_before: 0x1111_2222,
            query_address: None,
            query_output: Some(CAMERA),
            frustum_result: Ok(0xfeed_face),
            queried: false,
            called: false,
        }
    }
}

impl FrameHost for Calls {
    fn heap(&mut self) -> &mut Heap {
        &mut self.heap
    }

    fn query(
        &mut self,
        receiver: u32,
        method: u32,
        iid: u32,
        out: &mut u32,
    ) -> Result<u32, LightError> {
        if let Some(address) = self.query_address {
            assert!(std::ptr::eq(std::ptr::from_ref(out), address));
        }
        assert_eq!(
            (receiver, method, iid, *out),
            (VIEW, 0x1004_d140, 0x12, self.query_before)
        );
        assert!(!self.queried);
        self.queried = true;
        if let Some(value) = self.query_output {
            *out = value;
        }
        self.query_result.clone()
    }

    fn prepass(&mut self, _: u32, _: u32, _: u32, _: u32, _: u32) -> Result<u32, LightError> {
        panic!("unexpected prepass")
    }
}

impl FrameCameraHost for Calls {
    fn frustum(
        &mut self,
        receiver: u32,
        method: u32,
        destination: u32,
        output: &mut [u32; 0x568 / 4],
        selection_address: u32,
        selection: &[u32; 2],
    ) -> Result<u32, LightError> {
        assert!(self.queried && !self.called);
        assert_eq!((receiver, method), (CAMERA, 0x1004_d9c0));
        assert_eq!(destination, STACK + 0x13c);
        assert_eq!(selection_address, STACK + 0x3c);
        assert_eq!(*selection, [0, 0]);
        self.called = true;
        output[0] = 0x1234_5678;
        self.frustum_result.clone()
    }
}

fn frame() -> [u32; 0x6a4 / 4] {
    let mut stack = [0xa5a5_a5a5; 0x6a4 / 4];
    stack[0x50 / 4] = 0x1111_2222;
    stack
}

#[test]
fn query_result_is_ignored_and_pending_arguments_keep_stack_addresses() {
    for result in [0, 1, u32::MAX] {
        let mut host = Calls::new();
        host.query_result = Ok(result);
        let mut stack = frame();
        host.query_address = Some(std::ptr::from_ref(&stack[0x50 / 4]));
        let mut expected = stack;
        expected[0x3c / 4..0x44 / 4].fill(0);
        expected[0x50 / 4] = CAMERA;
        expected[0x13c / 4] = 0x1234_5678;
        assert_eq!(
            camera_11447(&mut host, VIEW, IMAGE, STACK, &mut stack),
            Ok(FrameBoundsCall {
                receiver: 0xfeed_face,
                arguments: [0, STACK + 0x70, STACK + 0x44, IMAGE + 0x71910],
            })
        );
        assert!(host.called);
        assert_eq!(stack, expected);
    }
}

#[test]
fn failed_query_can_reuse_the_incoming_pointer() {
    let mut host = Calls::new();
    host.query_output = None;
    host.query_before = CAMERA;
    let mut stack = frame();
    stack[0x50 / 4] = CAMERA;
    assert!(camera_11447(&mut host, VIEW, IMAGE, STACK, &mut stack).is_ok());
    assert!(host.called);
}

#[test]
fn faults_preserve_the_writes_before_each_virtual_call() {
    for (block, rva, address, queried, cleared) in [
        (VIEW, 0x11447, VIEW, false, false),
        (VIEW_TABLE, 0x11455, VIEW_TABLE, false, false),
        (CAMERA, 0x11476, CAMERA, true, true),
        (CAMERA_TABLE, 0x11481, CAMERA_TABLE + 0x4c, true, true),
    ] {
        let mut host = Calls::new();
        host.heap.blocks.remove(&block);
        let mut stack = frame();
        assert_eq!(
            camera_11447(&mut host, VIEW, IMAGE, STACK, &mut stack),
            Err(LightError::Read { rva, address })
        );
        assert_eq!(host.queried, queried);
        assert!(!host.called);
        assert_eq!(
            &stack[0x3c / 4..0x44 / 4],
            if cleared { &[0, 0] } else { &[0xa5a5_a5a5; 2] }
        );
    }
}

#[test]
fn callback_errors_leave_partial_output_and_skip_the_bounds_call() {
    let error = LightError::MissingBinding {
        rva: 0x11481,
        receiver: CAMERA,
        slot: 0x4c,
    };
    let mut host = Calls::new();
    host.frustum_result = Err(error.clone());
    let mut stack = frame();
    assert_eq!(
        camera_11447(&mut host, VIEW, IMAGE, STACK, &mut stack),
        Err(error)
    );
    assert_eq!(stack[0x13c / 4], 0x1234_5678);
    assert_eq!(&stack[0x3c / 4..0x44 / 4], &[0, 0]);
}
