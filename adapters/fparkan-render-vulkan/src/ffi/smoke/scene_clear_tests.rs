use super::*;
use crate::{VulkanModelPreview, VulkanStaticCamera};

fn depth_clear(x: i32, y: i32, width: u32, height: u32) -> PendingClear {
    PendingClear {
        attachment: vk::ClearAttachment::default()
            .aspect_mask(vk::ImageAspectFlags::DEPTH)
            .clear_value(vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            }),
        rect: vk::ClearRect::default()
            .rect(vk::Rect2D {
                offset: vk::Offset2D { x, y },
                extent: vk::Extent2D { width, height },
            })
            .layer_count(1),
    }
}

fn clear_positions(
    order: &[usize],
    previews: &[VulkanModelPreview],
    uploaded_start: Option<usize>,
    startup_end: usize,
    reflected: bool,
    pending: &mut Option<(PendingClear, usize)>,
) -> Vec<Option<usize>> {
    let mut recorded = Vec::new();
    for group in preview_draw_groups(order, previews, uploaded_start, reflected) {
        let model = previews
            .iter()
            .any(|preview| preview.ranges.contains(&group.start));
        if let Some((clear, _)) =
            take_scene_clear(pending, reflected, startup_end, Some(group.start), model)
        {
            assert_eq!(clear.attachment.aspect_mask, vk::ImageAspectFlags::DEPTH);
            assert_eq!(
                clear.rect.rect.extent,
                vk::Extent2D {
                    width: 800,
                    height: 600
                }
            );
            recorded.push(Some(group.start));
        }
    }
    if take_scene_clear(pending, reflected, startup_end, None, false).is_some() {
        recorded.push(None);
    }
    recorded
}

#[test]
fn scene_clear_stays_after_permuted_world_near_and_appended_ranges() {
    // The first HUD range is 6, the startup scene ends at 8. Appended
    // scene ranges 8 and 9 and the near ranges 4, 5 precede the HUD.
    let order = [0, 1, 8, 9, 3, 2, 5, 4, 6, 7];
    let initial = depth_clear(9, 13, 100, 100);
    let mut pending_clears = vec![initial];
    let before = pending_clears.len();
    pending_clears.push(depth_clear(0, 0, 800, 600));
    let mut pending = take_pending_clear(&mut pending_clears, before).map(|clear| (clear, 6));
    assert_eq!(pending_clears.len(), 1);
    assert_eq!(pending_clears[0].rect.rect, initial.rect.rect);

    assert!(clear_positions(&order, &[], None, 8, true, &mut pending).is_empty());
    assert!(pending.is_some());
    assert_eq!(
        clear_positions(&order, &[], None, 8, false, &mut pending),
        [Some(6)]
    );
    assert!(pending.is_none());
    assert_eq!(pending_clears.len(), 1);
    assert_eq!(pending_clears[0].rect.rect, initial.rect.rect);
}

#[test]
fn scene_clear_precedes_the_first_static_or_instrument_preview_group() {
    let static_preview = VulkanModelPreview {
        camera: VulkanPreviewCamera::Static(VulkanStaticCamera::default()),
        ranges: 8..10,
        draw_before: Some(5),
        viewport: VulkanPreviewViewport::Relative([0.1, 0.1, 0.4, 0.6]),
        eye: [0.0; 3],
        lights: Default::default(),
        lighting_floor: None,
    };
    let order = [0, 1, 6, 7, 2, 3, 4, 5, 8, 9];
    let mut pending = Some((depth_clear(0, 0, 800, 600), 5));
    // The uploaded model is inserted before HUD 5 and is outside startup_end.
    assert_eq!(
        clear_positions(&order, &[static_preview], Some(8), 6, false, &mut pending),
        [Some(8)]
    );
    assert!(pending.is_none());

    let instrument = |side, ranges| VulkanModelPreview {
        camera: VulkanPreviewCamera::Instrument {
            side,
            matrix: VulkanStaticCamera::default()
                .clip_from_world
                .map(f32::to_bits),
            fov: 1.0f32.to_bits(),
        },
        ranges,
        draw_before: None,
        viewport: VulkanPreviewViewport::Pixels(if side == 0 {
            [11, 394, 171, 554]
        } else {
            [629, 394, 789, 554]
        }),
        eye: [0.0; 3],
        lights: Default::default(),
        lighting_floor: None,
    };
    let previews = [instrument(0, 4..5), instrument(1, 7..8)];
    let order = [0, 1, 2, 3, 4, 5, 6, 7];
    let mut pending = Some((depth_clear(0, 0, 800, 600), 6));
    assert!(clear_positions(&order, &previews, None, 8, true, &mut pending).is_empty());
    // Both model groups are before HUD 6. Only the first consumes the Clear.
    assert_eq!(
        clear_positions(&order, &previews, None, 8, false, &mut pending),
        [Some(4)]
    );
    assert!(pending.is_none());
}

#[test]
fn scene_clear_without_interface_records_once_at_main_pass_end() {
    let order = [0, 1, 4, 5, 2, 3];
    let mut pending = Some((depth_clear(0, 0, 800, 600), 4));
    assert!(clear_positions(&order, &[], None, 4, true, &mut pending).is_empty());
    assert_eq!(
        clear_positions(&order, &[], None, 4, false, &mut pending),
        [None]
    );
    assert!(clear_positions(&order, &[], None, 4, false, &mut pending).is_empty());

    let mut pending = Some((depth_clear(0, 0, 800, 600), 0));
    assert_eq!(
        clear_positions(&[], &[], None, 0, false, &mut pending),
        [None]
    );
    let mut pending_clears = vec![depth_clear(0, 0, 800, 600)];
    let before = pending_clears.len();
    let mut pending = take_pending_clear(&mut pending_clears, before).map(|clear| (clear, 4));
    assert!(clear_positions(&order, &[], None, 4, false, &mut pending).is_empty());
    assert_eq!(pending_clears.len(), 1);
}
