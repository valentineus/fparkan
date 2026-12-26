use super::{
    convergence::{
        convergence_2a610, normalize_direction_on_stack, WeaponSightAxis, WeaponSightHost,
    },
    geometry::launch_basis_2b0f0,
    weapon, ProjectileCommand, WeaponFireArithmetic, WeaponFireError, WeaponFireHost, C0, C3, ONE,
};
use crate::control::{
    camera::points::{try_evaluate_point_1b4f0, PointArithmetic, PointOutputs},
    detached::damage::set_scene_node_125f0,
    effect_basis::placement::length_squared_3650,
    pose::velocity::transform_direction,
    vector::{add_13a10, vector_3600},
};
use crate::X87Stack;

fn evaluate_launch_point<H: WeaponFireHost>(
    host: &mut H,
    owner: H::Owner,
    cpt: u32,
    mode: u32,
    position: Option<&mut [u32; 3]>,
    direction: Option<&mut [u32; 3]>,
    arithmetic: PointArithmetic<'_>,
) -> Result<(), WeaponFireError<H::Error>> {
    let (point, scale) = host.point(owner, cpt).map_err(WeaponFireError::Host)?;
    let mut memory = [0; 88];
    try_evaluate_point_1b4f0(
        point,
        scale,
        mode,
        PointOutputs {
            position: position.as_ref().map(|_| 0),
            direction: direction.as_ref().map(|_| 12),
        },
        &mut memory,
        arithmetic,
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
    for (offset, output) in [(0, position), (12, direction)] {
        if let Some(output) = output {
            for (word, bytes) in output
                .iter_mut()
                .zip(memory[offset..offset + 12].chunks_exact(4))
            {
                *word = u32::from_le_bytes(bytes.try_into().unwrap());
            }
        }
    }
    Ok(())
}

struct LaunchSight<'a, H: WeaponFireHost> {
    host: &'a mut H,
    device: H::Device,
}

impl<H: WeaponFireHost> WeaponSightHost for LaunchSight<'_, H> {
    type Error = WeaponFireError<H::Error>;

    fn sight_cpt(&mut self, axis: WeaponSightAxis) -> Result<u32, Self::Error> {
        let index = match axis {
            WeaponSightAxis::Direction => 0,
            WeaponSightAxis::Origin => 1,
        };
        Ok(weapon(self.host, self.device)?.sight_cpts[index])
    }

    fn ray_filter(&mut self) -> Result<u32, Self::Error> {
        self.host.sight_ray_filter().map_err(WeaponFireError::Host)
    }

    fn minimum_range(&mut self) -> Result<u32, Self::Error> {
        self.host
            .sight_minimum_range()
            .map_err(WeaponFireError::Host)
    }

    fn point(
        &mut self,
        cpt: u32,
        mode: u32,
        position: Option<&mut [u32; 3]>,
        direction: Option<&mut [u32; 3]>,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    ) -> Result<(), Self::Error> {
        let owner = self
            .host
            .owner(self.device)
            .map_err(WeaponFireError::Host)?;
        evaluate_launch_point(
            self.host,
            owner,
            cpt,
            mode,
            position,
            direction,
            PointArithmetic { stack, mxcsr },
        )
    }

    fn ray(
        &mut self,
        start: &[u32; 3],
        end: &[u32; 3],
        rect: &[u32; 4],
        hit: &mut [u32; 8],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    ) -> Result<i32, Self::Error> {
        let owner = self
            .host
            .owner(self.device)
            .map_err(WeaponFireError::Host)?;
        self.host
            .sight_ray(owner, start, end, rect, hit, stack, mxcsr)
            .map_err(WeaponFireError::Host)
    }
}

pub(super) fn create_projectile<H: WeaponFireHost>(
    host: &mut H,
    device: H::Device,
    cpt: u32,
    arithmetic: &mut WeaponFireArithmetic<'_>,
) -> Result<(), WeaponFireError<H::Error>> {
    let owner = host.owner(device).map_err(WeaponFireError::Host)?;
    let mut position = [0; 3];
    let mut direction = [0; 3];
    evaluate_launch_point(
        host,
        owner,
        cpt,
        2,
        Some(&mut position),
        Some(&mut direction),
        PointArithmetic {
            stack: arithmetic.stack,
            mxcsr: arithmetic.mxcsr,
        },
    )?;
    normalize_direction_on_stack(
        &mut direction,
        arithmetic.stack,
        arithmetic.mxcsr,
        arithmetic.normalize_cell,
    );
    let direction_cpt = weapon(host, device)?.sight_cpts[0];
    arithmetic.stack.fstp_st0();

    if direction_cpt != u32::MAX {
        let view = weapon(host, device)?;
        if view.sight_cpts[1] != u32::MAX {
            arithmetic.stack.fld_m32(view.convergence_gate);
            if arithmetic.stack.fcomp_m32(0) & C3 != 0 {
                convergence_2a610(
                    &mut LaunchSight { host, device },
                    arithmetic.stack,
                    position,
                    &mut direction,
                    arithmetic.mxcsr,
                    arithmetic.normalize_cell,
                )?;
            }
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
