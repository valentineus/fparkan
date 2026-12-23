use super::*;

#[test]
fn terrain_reflection_view_matches_native_scene_calls() {
    // s7j4-clear.txt, s7j4-clear.cpp: all options, counts, rectangles and Clear outcomes.
    let saved = [0x3d4ccccd, 0x41200000, 0, 0x3f800000];
    let params = [0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4];
    for use_reflections in [0, 1, 2, 0x100, 0x80000000, 0xffffffff] {
        for count in [0, 1, 2] {
            for rect in [[0, 0, 800, 600], [629, 394, 789, 554], [11, 394, 171, 554]] {
                let [x, y, right, bottom] = rect;
                let initial_vp = [x, y, right - x, bottom - y, 0, 0x3f800000];
                let layer_vp = [x, y, right - x, bottom - y, 0x3dcccccd, 0x3f7d70a4];
                for hr in [Some(0), Some(0x80004005), None] {
                    let (mut dx7, mut ngi) = started_textures();
                    ngi.terrain_camera(&mut dx7, Some(&MATRIX), 0x3fa66666, rect, None);
                    assert_eq!(dx7.viewport(), Some(initial_vp));
                    let renderer = renderer_mut(&mut ngi.heap, ngi.world_renderer);
                    // The oracle supplies these renderer inputs before 0x1ea40.
                    renderer[10..23].copy_from_slice(&[
                        800, 600, 0, 0x3f800000, 0x3d4ccccd, 0x41200000, 0, 0, 0, 0, 0x3f800000,
                        0x3fa66666, 0x3dcccccd,
                    ]);
                    assert_eq!(basis(&ngi), MATRIX);
                    ngi.globals.hresult = 0xdead9012;
                    dx7.view_log.clear();
                    let initial_view = dx7.transform(2).unwrap();
                    let initial_projection = dx7.transform(3).unwrap();
                    let layer = &ngi.terrain_view.layers[16];
                    assert_eq!(layer.params_1e330()[1..5], params);
                    let before = (layer.desc, layer.saved);
                    let mut clears = 0;
                    let view = ngi.terrain_scene_12(
                        &mut dx7,
                        |dx7| dx7,
                        |dx7, ngi, clear_rect| {
                            assert_eq!(clears, 0);
                            assert_eq!(clear_rect, None);
                            assert!(dx7.view_log.is_empty());
                            assert_eq!(dx7.viewport(), Some(initial_vp));
                            assert_eq!(dx7.transform(3), Some(initial_projection));
                            assert_eq!(ngi.globals.hresult, 0xdead9012);
                            assert_eq!(ngi.terrain_view.layers[16].desc, before.0);
                            if let Some(hr) = hr {
                                ngi.globals.hresult = hr;
                            }
                            clears += 1;
                        },
                        use_reflections,
                        count,
                    );
                    assert_eq!(clears, usize::from(use_reflections != 0));
                    let layer = &ngi.terrain_view.layers[16];
                    if use_reflections == 0 || count == 0 {
                        assert!(view.is_none());
                        assert!(dx7.view_log.is_empty());
                        assert_eq!(dx7.transform(3), Some(initial_projection));
                        assert_eq!((layer.desc, layer.saved), before);
                        assert_eq!(
                            ngi.globals.hresult,
                            if use_reflections == 0 {
                                0xdead9012
                            } else {
                                hr.unwrap_or(0xdead9012)
                            }
                        );
                    } else {
                        let view = view.unwrap();
                        assert_eq!(view.viewport, layer_vp);
                        assert_eq!(view.view, initial_view);
                        assert_eq!(
                            [view.projection[10], view.projection[14]],
                            [0x3f1b09d9, 0xbe9b09d9]
                        );
                        assert_eq!(layer.saved, saved);
                        assert_eq!(
                            [layer.desc[1], layer.desc[2], layer.desc[19], layer.desc[20]],
                            saved
                        );
                        assert_log(
                            &mut dx7,
                            &[(0, &layer_vp), (3, &view.projection), (0, &initial_vp)],
                        );
                        assert_eq!(dx7.transform(3), Some(view.projection));
                        assert_eq!(
                            &renderer_ref(&ngi.heap, ngi.world_renderer)[14..16],
                            &params[..2]
                        );
                    }
                    assert_eq!(basis(&ngi), MATRIX);
                    assert_eq!(dx7.transform(2), Some(initial_view));
                    assert_eq!(dx7.viewport(), Some(initial_vp));
                }
            }
        }
    }
}
