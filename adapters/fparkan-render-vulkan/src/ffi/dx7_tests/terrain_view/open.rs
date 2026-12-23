use super::*;

#[test]
fn terrain_open_keeps_the_instrument_selected_until_the_next_main_open() {
    let (mut dx7, mut ngi) = started_layers();
    let shade = ngi.terrain_buffers.shade_71f78;
    let buffers = ngi.terrain_buffers.primitive_buffers;
    let refs = renderer(&ngi)[1];
    let main = ngi.terrain_view.main;
    let instrument = ngi.terrain_view.instruments[0];
    assert_ne!(buffers[0], buffers[1]);
    assert_ne!(buffers[1], 0);
    ngi.terrain_view.instruments[0].component[0x220 / 4] = buffers[1];
    let assert_selected = |ngi: &Ngi, owner, component, buffer| {
        assert_eq!(ngi.terrain_view.owner_7355c, owner);
        assert_eq!(
            [0xc, 0x10, 0xbb8, 0xbcc].map(|offset| ngi.heap.word(shade + offset, 0)),
            [owner, buffer, component, 0]
        );
        assert_eq!(renderer(ngi)[1], refs);
    };
    let rect = [0, 0, 800, 600];
    ngi.prepare_terrain_camera(Some(&MATRIX), FOV, rect, None);
    let heap = ngi.heap.clone();
    assert_eq!(ngi.terrain_view.owner_7355c, 0);
    dx7.view_log.clear();
    assert_eq!(ngi.set_current_main_camera_13be5(&mut dx7), Some(0));
    assert_eq!(ngi.heap, heap);
    assert_log(&mut dx7, &[]);
    assert_eq!(ngi.terrain_view.owner_7355c, 0);
    assert_eq!(basis(&ngi), DEBUG_BASIS);
    assert_eq!(renderer(&ngi)[1], refs);

    let mut pair = ngi.terrain_view.main;
    assert_eq!(ngi.open_camera_4d4d0(&mut dx7, &mut pair), None);
    ngi.terrain_view.main = pair;
    assert_selected(&ngi, main.owner_address, main.component_address, buffers[0]);
    assert_log(&mut dx7, &[(3, &CAMERA_P), (2, &VIEW)]);
    assert_eq!(basis(&ngi), MATRIX);

    let mut matrix = MATRIX;
    matrix[3] = 0x43d00000;
    let small_rect = [0, 0, 256, 273];
    let mut clears = Vec::new();
    assert!(ngi
        .instrument_view(
            &mut dx7,
            |dx7| dx7,
            |_, _, rect| clears.push(rect),
            0,
            &matrix,
            0x3fa78d36,
            small_rect,
            false,
            0
        )
        .is_none());
    assert_eq!(clears, [Some(small_rect.map(|word| word as i32))]);
    assert_selected(
        &ngi,
        instrument.owner_address,
        instrument.component_address,
        buffers[1],
    );
    assert_eq!(basis(&ngi), MATRIX);
    assert_eq!(renderer(&ngi)[0x54 / 4], FOV);
    let views: Vec<_> = dx7.view_log.iter().filter(|(tag, _)| *tag == 2).collect();
    assert_eq!(views.len(), 2);
    assert_ne!(views[0].1.as_slice(), VIEW);
    assert_eq!(views[1].1.as_slice(), VIEW);
    dx7.view_log.clear();

    let mut next = MATRIX;
    next[7] = 0x44000000;
    let fov = 0x3fa66666;
    ngi.prepare_terrain_camera(Some(&next), fov, rect, None);
    assert_eq!(ngi.set_current_main_camera_13be5(&mut dx7), None);
    assert_selected(&ngi, main.owner_address, main.component_address, buffers[0]);
    assert_eq!(basis(&ngi), next);
    assert_eq!(renderer(&ngi)[0x54 / 4], fov);
    assert_eq!(dx7.view_log.iter().filter(|(tag, _)| *tag == 2).count(), 1);
    dx7.view_log.clear();
    let mut pair = ngi.terrain_view.main;
    assert_eq!(ngi.open_camera_4d4d0(&mut dx7, &mut pair), None);
    ngi.terrain_view.main = pair;
    assert_selected(&ngi, main.owner_address, main.component_address, buffers[0]);
    assert_log(&mut dx7, &[]);
}
