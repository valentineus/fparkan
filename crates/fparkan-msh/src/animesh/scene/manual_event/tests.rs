use super::*;

#[test]
fn routes_only_the_published_man_and_preserves_raw_arguments() {
    let packet = ManualScenePacket {
        event: 0x19,
        selector: 0x10,
        argument: 0x8765_4321,
    };
    let mut calls = Vec::new();
    assert_eq!(
        dispatch_manual_scene_event_1370(packet, Some(0x1004), |owner, selector, argument| {
            calls.push((owner, selector, argument));
            Ok::<_, ()>(())
        }),
        Ok(ManualSceneResult::Handled)
    );
    assert_eq!(calls, [(0x1004, 0x10, 0x8765_4321)]);
    assert_eq!(
        dispatch_manual_scene_event_1370(packet, None::<u32>, |_, _, _| Err("unexpected")),
        Ok(ManualSceneResult::Handled)
    );
    assert_eq!(
        dispatch_manual_scene_event_1370(
            ManualScenePacket {
                event: 0x10,
                ..packet
            },
            Some(0x1004),
            |_, _, _| Err("unexpected")
        ),
        Ok(ManualSceneResult::Unhandled)
    );
    assert_eq!(
        dispatch_manual_scene_event_1370(packet, Some(0x1004), |_, _, _| Err("owner fault")),
        Err("owner fault")
    );
}
