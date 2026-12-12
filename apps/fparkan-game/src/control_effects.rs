use super::{
    initial_native_effect_phase, AmbientEffectGpuSlot, ControlEffectFrameSample,
    ControlEffectInstanceKey, ControlEffectInstanceState, ControlEffectSlot, ControlSoundSlot,
    MissionRenderRoot, SceneSampleId, StaticVulkanApp,
};
use fparkan_fx::clock::{FxInstanceClock, FxPhaseProvider};
use fparkan_runtime::{
    autonomous_firing_effect_phases, control_damage_alarm_active, loaded_mission_assets,
    loaded_mission_control_device_tables, AutoDemoCombatEvent, Engine, FiringEffectInstance,
};
use std::collections::{HashMap, HashSet};

fn owner_control_capacity(
    engine: &Engine,
    roots: &[Option<MissionRenderRoot>],
    index: usize,
) -> Option<(f32, f32)> {
    let handle = roots.get(index)?.as_ref()?.handle;
    let table = loaded_mission_control_device_tables(engine)?
        .iter()
        .find(|table| table.handle == handle)?;
    Some((
        f32::from_bits(table.node_provider_amount_bits?),
        f32::from_bits(table.node_provider_maximum_amount_bits?),
    ))
}

fn owner_alarm_effect(
    engine: &Engine,
    roots: &[Option<MissionRenderRoot>],
    effect: ControlEffectInstanceKey,
) -> Option<bool> {
    let control = loaded_mission_assets(engine)?
        .object_component_controls
        .get(effect.object_index)?
        .get(effect.component_index)?
        .as_ref()?;
    if control.initial_effect_group != Some(effect.table_index)
        || !control.alarm_effect_rows.contains(&effect.row_index)
    {
        return None;
    }
    Some(
        roots
            .get(effect.object_index)
            .and_then(Option::as_ref)
            .is_some_and(|root| control_damage_alarm_active(engine, root.handle)),
    )
}

impl From<FiringEffectInstance> for ControlEffectInstanceKey {
    fn from(effect: FiringEffectInstance) -> Self {
        Self {
            object_index: effect.object_index,
            component_index: effect.component_index,
            table_index: effect.table_index,
            row_index: effect.row_index,
        }
    }
}

impl StaticVulkanApp {
    pub(super) fn sample_control_effects(
        &mut self,
        sample_id: SceneSampleId,
        clock_ms: u32,
        manager_flag: bool,
        player_shots: Vec<FiringEffectInstance>,
    ) -> (
        HashMap<ControlEffectInstanceKey, ControlEffectFrameSample>,
        HashSet<ControlEffectInstanceKey>,
    ) {
        let weapon_phases: HashMap<_, _> = self
            .cockpit
            .filter(|_| !self.uses_automatic_weapons())
            .and_then(|cockpit| {
                let weapons = self.player_weapon_banks.get(&cockpit.handle)?;
                Some(weapons.firing_effect_phases(cockpit.object_index))
            })
            .into_iter()
            .flatten()
            .chain(
                self.mission_engine
                    .iter()
                    .flat_map(autonomous_firing_effect_phases),
            )
            .map(|(effect, phase)| (effect.into(), phase))
            .collect();
        let mut samples = advance_control_effect_instances(
            &mut self.control_effect_instance_states,
            &self.ambient_effect_slots,
            &self.control_point_light_slots,
            &self.control_sound_slots,
            sample_id,
            clock_ms,
            manager_flag,
            |index| {
                owner_control_capacity(
                    self.mission_engine.as_ref()?,
                    &self.mission_render_roots,
                    index,
                )
            },
            |index| self.motion_effects.provider(index),
            |key| weapon_phases.get(&key).copied(),
            |key| {
                owner_alarm_effect(
                    self.mission_engine.as_ref()?,
                    &self.mission_render_roots,
                    key,
                )
            },
        );
        let mut direct_shot_sounds = activate_firing_flashes(
            &mut samples,
            &self.ambient_effect_slots,
            &self.control_point_light_slots,
            self.mission_frame
                .as_ref()
                .map_or(&[][..], |frame| &frame.autodemo_combat_events),
            player_shots,
            &weapon_phases,
        );
        // Weapon one-shots are already emitted with the projectile.
        direct_shot_sounds.extend(self.control_sound_slots.iter().filter_map(|sound| {
            let key = sound.effect.random_instance_key;
            (sound.effect.time_mode == 4
                && !sound.follows_weapon_phase
                && !sound.waits_for_windup
                && weapon_phases.contains_key(&key))
            .then_some(key)
        }));
        (samples, direct_shot_sounds)
    }

    // Effect.dll RVA 0x4b00, mode 1 for wind-up sounds. No manager +0x40 write here.
    pub(super) fn start_windup_sounds(
        &mut self,
        control_clock_ms: u32,
        manual: Vec<FiringEffectInstance>,
    ) {
        if self.audio.is_none() {
            return;
        }
        let autonomous = self.mission_frame.iter().flat_map(|frame| {
            frame
                .autodemo_combat_events
                .iter()
                .filter_map(|event| match event {
                    AutoDemoCombatEvent::WindupSound(sound) => Some(*sound),
                    _ => None,
                })
        });
        let keys: HashSet<_> = manual
            .into_iter()
            .chain(autonomous)
            .map(ControlEffectInstanceKey::from)
            .collect();
        if keys.is_empty() {
            return;
        }
        for sound in &self.control_sound_slots {
            let slot = &sound.effect;
            if !sound.waits_for_windup || !keys.contains(&slot.random_instance_key) {
                continue;
            }
            let state = self
                .control_effect_instance_states
                .entry(slot.random_instance_key)
                .or_insert_with(|| {
                    ControlEffectInstanceState::new(
                        slot.random_seed,
                        slot.header_flags,
                        slot.phase_jitter,
                        slot.random_shift,
                    )
                });
            let now = control_clock_ms as f32;
            // Opcode 10 immediately sets the origin and selects mode 1 on this instance.
            let clock = state.clock.get_or_insert_with(|| {
                FxInstanceClock::new(
                    slot.time_mode,
                    slot.header_flags,
                    slot.duration_seconds,
                    now,
                )
                .expect("prepared FX clock metadata")
            });
            clock.set_time(now, 1).expect("positive wind-up duration");
        }
    }
}

pub(super) fn advance_control_effect_instances(
    states: &mut HashMap<ControlEffectInstanceKey, ControlEffectInstanceState>,
    ambient_slots: &[AmbientEffectGpuSlot],
    point_light_slots: &[ControlEffectSlot],
    sound_slots: &[ControlSoundSlot],
    sample_id: SceneSampleId,
    control_clock_ms: u32,
    manager_flag: bool,
    owner_capacity: impl Fn(usize) -> Option<(f32, f32)>,
    owner_motion: impl Fn(usize) -> Option<FxPhaseProvider>,
    owner_effect_phase: impl Fn(ControlEffectInstanceKey) -> Option<f32>,
    owner_damage_alarm: impl Fn(ControlEffectInstanceKey) -> Option<bool>,
) -> HashMap<ControlEffectInstanceKey, ControlEffectFrameSample> {
    let mut specifications = HashMap::new();
    for slot in ambient_slots {
        specifications.entry(slot.random_instance_key).or_insert((
            slot.random_seed,
            slot.header_flags,
            slot.phase_jitter,
            slot.random_shift,
            slot.time_mode,
            slot.duration_seconds,
        ));
    }
    for slot in point_light_slots
        .iter()
        .chain(sound_slots.iter().filter_map(|slot| {
            let key = slot.effect.random_instance_key;
            ((!slot.waits_for_windup || states.contains_key(&key))
                && (!slot.follows_weapon_phase || owner_effect_phase(key).is_some()))
            .then_some(&slot.effect)
        }))
    {
        specifications.entry(slot.random_instance_key).or_insert((
            slot.random_seed,
            slot.header_flags,
            slot.phase_jitter,
            slot.random_shift,
            slot.time_mode,
            slot.duration_seconds,
        ));
    }

    specifications
        .into_iter()
        .map(
            |(key, (seed, flags, phase_jitter, random_shift, mode, duration))| {
                let state = states.entry(key).or_insert_with(|| {
                    ControlEffectInstanceState::new(seed, flags, phase_jitter, random_shift)
                });
                if state.last_update_id == Some(sample_id) {
                    return (key, state.sample);
                }
                let idle = FxPhaseProvider::idle();
                let mut provider = idle;
                let mut resolved = false;
                let alarm = (mode == 14 && flags & 0x40 != 0)
                    .then(|| owner_damage_alarm(key)).flatten();
                if mode == 14 {
                    let capacity = owner_capacity(key.object_index)
                        .and_then(|(remaining, capacity)| idle.with_control_capacity(remaining, capacity));
                    provider = capacity.unwrap_or(idle);
                    if state.clock.is_none() {
                        if alarm.is_none() {
                            eprintln!("render_coverage control_damage_fx_activation_approx=1 (instance={key:?})");
                        }
                        if capacity.is_none() && alarm != Some(false) {
                            eprintln!("render_coverage control_fx_owner_state_stub=1 (missing Control capacity; instance={key:?} mode={mode})");
                        }
                    }
                } else if mode == 4 {
                    if let Some(phase) = owner_effect_phase(key) {
                        provider.effect_value = phase;
                        resolved = true;
                    }
                } else if matches!(mode, 5 | 15) {
                    if let Some(motion) = owner_motion(key.object_index) {
                        provider = motion;
                        resolved = true;
                    }
                }
                if mode != 14 && !resolved && state.clock.is_none() && fparkan_fx::fx_time_mode_requires_owner_state(mode) {
                    eprintln!("render_coverage control_fx_owner_state_stub=1 (idle provider; instance={key:?} mode={mode})");
                }
                let clock = state.clock.get_or_insert_with(|| {
                    // All static-preview instances are created at scene time zero.
                    FxInstanceClock::new(mode, flags, duration, 0.0)
                        .expect("prepared FX clock metadata")
                });
                let now_ms = control_clock_ms as f32;
                let active = alarm.unwrap_or_else(|| provider.control_effect_active(mode));
                let phase = clock.update(now_ms).and_then(|()| {
                    clock.phase(now_ms, manager_flag, Some(&provider))
                });
                let instance_elapsed = clock.elapsed_seconds(now_ms).unwrap_or(0.0);
                if phase.is_none() && state.last_update_id.is_none() {
                    eprintln!("render_coverage control_fx_clock_unsupported=1 (instance={key:?} mode={mode})");
                }
                let phase = phase.filter(|_| active);
                let initial_phase = phase
                    .map(|phase| initial_native_effect_phase(flags, phase))
                    .unwrap_or(-1.0);
                state.advance(sample_id, control_clock_ms, initial_phase);
                state.sample.phase = phase;
                state.sample.elapsed_seconds = instance_elapsed;
                (key, state.sample)
            },
        )
        .collect()
}

fn activate_firing_flashes(
    samples: &mut HashMap<ControlEffectInstanceKey, ControlEffectFrameSample>,
    ambient_slots: &[AmbientEffectGpuSlot],
    point_light_slots: &[ControlEffectSlot],
    events: &[AutoDemoCombatEvent],
    player_effects: Vec<FiringEffectInstance>,
    weapon_phases: &HashMap<ControlEffectInstanceKey, f32>,
) -> HashSet<ControlEffectInstanceKey> {
    let autonomous_effects = events.iter().filter_map(|event| match *event {
        AutoDemoCombatEvent::Shot {
            effect_instance, ..
        } => effect_instance,
        _ => None,
    });
    player_effects
        .into_iter()
        .chain(autonomous_effects)
        .filter_map(|effect| {
            let key = ControlEffectInstanceKey::from(effect);
            let has_external_flash = ambient_slots
                .iter()
                .any(|slot| slot.random_instance_key == key && slot.time_mode == 4)
                || point_light_slots
                    .iter()
                    .any(|slot| slot.random_instance_key == key && slot.time_mode == 4);
            if !has_external_flash {
                return None;
            }
            let sample = samples.get_mut(&key)?;
            if !weapon_phases.contains_key(&key) {
                // shortcut: a shot supplies one visual sample when the bound node is unavailable.
                sample.phase = Some(0.5);
                sample.elapsed_seconds = 0.0;
            }
            Some(key)
        })
        .collect()
}
