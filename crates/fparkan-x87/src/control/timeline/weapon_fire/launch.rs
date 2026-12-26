use super::{
    geometry::launch_basis_2b0f0, weapon, ProjectileCommand, WeaponFireArithmetic, WeaponFireError,
    WeaponFireHost, C0, C3, ONE,
};
use crate::control::{
    camera::points::{try_evaluate_point_1b4f0, PointArithmetic, PointOutputs},
    detached::damage::set_scene_node_125f0,
    effect_basis::placement::length_squared_3650,
    pose::velocity::transform_direction,
    vector::{add_13a10, vector_3600},
};
use crate::ngi32::fast::normalize_length_1df50;

pub(super) fn create_projectile<H: WeaponFireHost>(
    host: &mut H,
    device: H::Device,
    cpt: u32,
    arithmetic: &mut WeaponFireArithmetic<'_>,
) -> Result<(), WeaponFireError<H::Error>> {
    let owner = host.owner(device).map_err(WeaponFireError::Host)?;
    let (point, scale) = host.point(owner, cpt).map_err(WeaponFireError::Host)?;
    let mut memory = [0; 88];
    try_evaluate_point_1b4f0(
        point,
        scale,
        2,
        PointOutputs {
            position: Some(0),
            direction: Some(12),
        },
        &mut memory,
        PointArithmetic {
            stack: arithmetic.stack,
            mxcsr: arithmetic.mxcsr,
        },
        |node, mode, memory, stack, mxcsr| {
            let matrix = host
                .point_matrix(owner, node, mode, stack, mxcsr)
                .map_err(WeaponFireError::Host)?;
            if let Some(matrix) = matrix {
                for (bytes, word) in memory[24..].chunks_exact_mut(4).zip(matrix) {
                    bytes.copy_from_slice(&word.to_le_bytes());
                }
            }
            Ok::<_, WeaponFireError<H::Error>>(matrix.map(|_| 24))
        },
    )?;
    normalize_length_1df50(
        &mut memory[..24],
        12,
        arithmetic.normalize_cell,
        arithmetic.mxcsr,
        arithmetic.stack,
    );
    arithmetic.stack.fstp_st0();
    let mut position =
        std::array::from_fn(|i| u32::from_le_bytes(memory[4 * i..4 * i + 4].try_into().unwrap()));
    let mut direction = std::array::from_fn(|i| {
        u32::from_le_bytes(memory[12 + 4 * i..16 + 4 * i].try_into().unwrap())
    });

    let view = weapon(host, device)?;
    if view.sight_cpts[0] != u32::MAX && view.sight_cpts[1] != u32::MAX {
        arithmetic.stack.fld_m32(view.convergence_gate);
        if arithmetic.stack.fcomp_m32(0) & C3 != 0 {
            host.converge_2a610(device, &mut position, &mut direction, arithmetic)
                .map_err(WeaponFireError::Host)?;
        }
    }
    // The Control initializer at 0x2b0d0 writes these reference words.
    let matrix = launch_basis_2b0f0(
        arithmetic.stack,
        direction,
        [0, 0, ONE],
        position,
        arithmetic.mxcsr,
        arithmetic.normalize_cell,
    );

    let queue = host.get_queue(arithmetic).map_err(WeaponFireError::Host)?;
    let token = host
        .queue_30(queue, u32::MAX, &matrix, 0, arithmetic)
        .map_err(WeaponFireError::Host)?;
    let asset = weapon(host, device)?.asset;
    let (name, archive) = (*asset.name, *asset.archive);
    if let Some(projectile) = host
        .create_object(9, &name, &archive, token, arithmetic)
        .map_err(WeaponFireError::Host)?
    {
        initialize_projectile(host, device, projectile, &matrix, position, arithmetic)?;
    }
    Ok(())
}

fn initialize_projectile<H: WeaponFireHost>(
    host: &mut H,
    device: H::Device,
    projectile: H::Object,
    matrix: &[u32; 16],
    position: [u32; 3],
    arithmetic: &mut WeaponFireArithmetic<'_>,
) -> Result<(), WeaponFireError<H::Error>> {
    let owner = host.owner(device).map_err(WeaponFireError::Host)?;
    let mut shooter_scene = host
        .shooter_scene_24(owner, arithmetic)
        .map_err(WeaponFireError::Host)?;
    let mut initial_direction = [0; 3];
    if let Some(interface) = host
        .query_projectile(projectile, 0x16, arithmetic)
        .map_err(WeaponFireError::Host)?
    {
        let owner = host.owner(device).map_err(WeaponFireError::Host)?;
        let source = host
            .shooter_word_550(owner)
            .map_err(WeaponFireError::Host)?;
        host.projectile_command(interface, ProjectileCommand::Source28(source), arithmetic)
            .map_err(WeaponFireError::Host)?;
        host.projectile_command(
            interface,
            ProjectileCommand::ShooterProperty18 {
                selector: 0x7f,
                value: &mut shooter_scene,
            },
            arithmetic,
        )
        .map_err(WeaponFireError::Host)?;
        host.projectile_command(
            interface,
            ProjectileCommand::DeviceProperty18 {
                selector: 0xb4,
                source: device,
            },
            arithmetic,
        )
        .map_err(WeaponFireError::Host)?;
        initial_direction = host
            .projectile_vector_14(interface, 0x20, arithmetic)
            .map_err(WeaponFireError::Host)?;
    }

    if let Some(interface) = host
        .query_projectile(projectile, 0x0a, arithmetic)
        .map_err(WeaponFireError::Host)?
    {
        length_squared_3650(arithmetic.stack, initial_direction);
        let special = arithmetic.stack.fcomp_m32(0) & (C0 | C3) == 0;
        let mut velocity = [0; 3];
        if !special {
            let speed = weapon(host, device)?.muzzle_speed;
            velocity = transform_direction(matrix, vector_3600(0, speed, 0), arithmetic.stack);
        }
        let owner = host.owner(device).map_err(WeaponFireError::Host)?;
        let inherited = host
            .shooter_velocity_200(owner)
            .map_err(WeaponFireError::Host)?;
        add_13a10(&mut velocity, inherited, arithmetic.stack);
        host.projectile_command(
            interface,
            ProjectileCommand::Velocity18(velocity),
            arithmetic,
        )
        .map_err(WeaponFireError::Host)?;
        if special {
            host.projectile_command(
                interface,
                ProjectileCommand::Direction0c(initial_direction),
                arithmetic,
            )
            .map_err(WeaponFireError::Host)?;
        }
    }

    if let Some(interface) = host
        .query_projectile(projectile, 0x204, arithmetic)
        .map_err(WeaponFireError::Host)?
    {
        host.projectile_command(
            interface,
            ProjectileCommand::Target40 { source: device },
            arithmetic,
        )
        .map_err(WeaponFireError::Host)?;
    }
    if let Some(interface) = host
        .query_projectile(projectile, 0x13, arithmetic)
        .map_err(WeaponFireError::Host)?
    {
        let mut pair = [0; 8];
        set_scene_node_125f0(&mut pair, shooter_scene, 0);
        host.projectile_command(
            interface,
            ProjectileCommand::Scene44 {
                pair: &pair,
                flags: 0,
                mode: 2,
                position,
            },
            arithmetic,
        )
        .map_err(WeaponFireError::Host)?;
    }
    let asset = weapon(host, device)?.asset;
    let (name, archive) = (*asset.name, *asset.archive);
    let player = host
        .get_net_player_num(&name, &archive, [0, u32::MAX, 0, 0, 0], arithmetic)
        .map_err(WeaponFireError::Host)?;
    host.add_object_to_game(projectile, player, arithmetic)
        .map_err(WeaponFireError::Host)
}
