use fparkan_x87::X87Stack;

#[test]
fn normal_conversion_keeps_stack_balanced() {
    let mut stack = X87Stack::EMPTY;
    let result = super::decode_normal([0, 32767, -32767], 0x3800_0100, &mut stack);
    assert_eq!(result, [0, 0x3f80_0000, 0xbf80_0000]);
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);
}
