use std::{collections::HashMap, path::Path, sync::Arc};

use fparkan_assets::PreparedComponentControl;
use fparkan_fx::{decode_fxid, FxDocument, FxOpcode};
use fparkan_resource::{archive_path, resource_name, CachedResourceRepository, ResourceRepository};
use fparkan_vfs::DirectoryVfs;

use super::world3d_system::{WearManager, WearRequest, WearRow};

/// Effect.dll FxMgr +0x78/+0x7c: the material list of one manager.
/// The port keeps the two raw strings, one list per object or projectile type.
#[derive(Default)]
pub(super) struct FxMaterialList(Vec<([u8; 32], [u8; 32])>);

fn cstr_6400<'a>(field: &'a [u8; 32], label: &str) -> &'a [u8] {
    let end = field
        .iter()
        .position(|&b| b == 0)
        .unwrap_or_else(|| panic!("Effect.dll RVA 0x6400: unterminated {label}"));
    &field[..end]
}

// Effect.dll RVA 0x6400, caller stand-in for the empty test, _strcmpi
// list search and append. The caller makes the one-row wear request instead
// of sprintf, MatMgr+0x1c and handle shift; list capacity is not modelled.
pub(super) fn fx_get_material_6400(
    list: &mut FxMaterialList,
    archive: &[u8; 32],
    name: &[u8; 32],
) -> bool {
    if archive[0] == 0 || name[0] == 0 {
        return false;
    }
    let a = cstr_6400(archive, "archive");
    let n = cstr_6400(name, "name");
    if list.0.iter().any(|(ea, en)| {
        cstr_6400(ea, "archive").eq_ignore_ascii_case(a)
            && cstr_6400(en, "name").eq_ignore_ascii_case(n)
    }) {
        return false;
    }
    list.0.push((*archive, *name));
    true
}

pub(super) struct EffectWearBuilder {
    repository: CachedResourceRepository,
    documents: HashMap<(Vec<u8>, Vec<u8>), FxDocument>,
    rows: HashMap<Vec<u8>, WearRow>,
}

impl EffectWearBuilder {
    pub(super) fn new(root: &Path) -> Self {
        Self {
            repository: CachedResourceRepository::new(Arc::new(DirectoryVfs::new(root))),
            documents: HashMap::new(),
            rows: HashMap::new(),
        }
    }

    // FParkan glue: the build-time effects of the component, tag-9 shields
    // first (capture), then initial Control 0x2800 group and FX commands in
    // their original order. Opcode 5 uses the same FxMgr and needs owner
    // query 0x204; the capture proves this for fr_l_gener and fr_l_plant.
    // Other fortif controls with op-5 rows are an inference from those cases.
    pub(super) fn component(
        &mut self,
        control: &PreparedComponentControl,
        manager: WearManager,
        list: &mut FxMaterialList,
        out: &mut Vec<WearRequest>,
    ) -> Result<(), String> {
        for record in control
            .typed_records
            .iter()
            .filter(|record| record.tag == 9)
        {
            let mut archive = [0; 32];
            let mut name = [0; 32];
            for (word, chunk) in record.fixed_words[27..35]
                .iter()
                .zip(archive.chunks_exact_mut(4))
            {
                chunk.copy_from_slice(&word.to_le_bytes());
            }
            for (word, chunk) in record.fixed_words[35..43]
                .iter()
                .zip(name.chunks_exact_mut(4))
            {
                chunk.copy_from_slice(&word.to_le_bytes());
            }
            self.effect(&archive, &name, manager, list, out)?;
        }
        for row in &control.initial_fx_rows {
            assert_eq!(row.raw_condition[0] & 0x6000_0000, 0,
                "Control.dll RVA 0x22c0: the row condition needs the control state +0x378, not made");
            self.effect(
                &row.resource.archive,
                &row.resource.name,
                manager,
                list,
                out,
            )?;
        }
        Ok(())
    }

    fn effect(
        &mut self,
        archive: &[u8; 32],
        name: &[u8; 32],
        manager: WearManager,
        list: &mut FxMaterialList,
        out: &mut Vec<WearRequest>,
    ) -> Result<(), String> {
        let read = |field: &[u8; 32]| {
            field
                .iter()
                .position(|&b| b == 0)
                .ok_or("Effect.dll RVA 0x4320: unterminated FXID reference".to_string())
        };
        let archive = &archive[..read(archive)?];
        let name = &name[..read(name)?];
        if archive.is_empty() || name.is_empty() {
            return Err("Effect.dll RVA 0x4320: empty FXID archive or name".into());
        }
        let shown = format!(
            "Effect.dll RVA 0x4320: {}/{}",
            String::from_utf8_lossy(archive),
            String::from_utf8_lossy(name)
        );
        let key = (archive.to_ascii_lowercase(), name.to_ascii_lowercase());
        let document = match self.documents.entry(key) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let library = self
                    .repository
                    .open_archive_unchanged(
                        &archive_path(archive).map_err(|err| format!("{shown}: {err}"))?,
                    )
                    .map_err(|err| format!("{shown}: {err}"))?;
                let resource = self
                    .repository
                    .find(library, &resource_name(name))
                    .map_err(|err| format!("{shown}: {err}"))?
                    .ok_or_else(|| format!("{shown}: missing FXID"))?;
                let bytes = self
                    .repository
                    .read(resource)
                    .map_err(|err| format!("{shown}: {err}"))?;
                entry.insert(
                    decode_fxid(Arc::from(bytes.into_owned()))
                        .map_err(|err| format!("{shown}: {err}"))?,
                )
            }
        };
        for command in document.commands() {
            if !matches!(
                command.opcode,
                FxOpcode::Op3
                    | FxOpcode::Op4
                    | FxOpcode::Op5
                    | FxOpcode::Op7
                    | FxOpcode::Op8
                    | FxOpcode::Op9
                    | FxOpcode::Op10
            ) {
                continue;
            }
            let reference = command
                .resource_refs
                .first()
                .ok_or_else(|| format!("{shown}: material ref missing"))?;
            if !fx_get_material_6400(list, &reference.archive_raw, &reference.name_raw) {
                continue;
            }
            let name = cstr_6400(&reference.name_raw, "name");
            let key = name.to_ascii_uppercase();
            let row = match self.rows.entry(key) {
                std::collections::hash_map::Entry::Occupied(entry) => entry.get().clone(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let mut bytes = b"1\r\n0 ".to_vec();
                    bytes.extend_from_slice(name);
                    bytes.extend_from_slice(b"\r\n");
                    let shown = format!("Effect.dll RVA 0x6400: {}", String::from_utf8_lossy(name));
                    let table = fparkan_material::decode_wear(&bytes)
                        .map_err(|err| format!("{shown}: {err}"))?;
                    let material = fparkan_material::resolve_material(&self.repository, &table, 0)
                        .map_err(|err| format!("{shown}: {err}"))?;
                    entry
                        .insert(WearRow {
                            name: table.entries[0].material.0.clone(),
                            attr: material.attr1,
                            phases: material
                                .document
                                .phases
                                .iter()
                                .map(|phase| phase.texture_raw)
                                .collect(),
                        })
                        .clone()
                }
            };
            out.push(WearRequest::effect(manager, row));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fparkan_assets::{prepare_mission_assets_with_repository, PreparedControlEffectSection};
    use fparkan_prototype::resolve_prototype_all;
    use std::path::PathBuf;

    fn raw(s: &[u8]) -> [u8; 32] {
        let mut result = [0; 32];
        result[..s.len()].copy_from_slice(s);
        result
    }

    #[test]
    fn fx_material_6400_list_vectors() {
        let mut list = FxMaterialList::default();
        let archive = raw(b"material.lib");
        let name = raw(b"Glow_R");
        assert!(!fx_get_material_6400(&mut list, &raw(b""), &[b'x'; 32]));
        assert!(!fx_get_material_6400(&mut list, &archive, &raw(b"")));
        assert!(list.0.is_empty());
        assert!(fx_get_material_6400(&mut list, &archive, &name));
        assert!(!fx_get_material_6400(
            &mut list,
            &raw(b"MATERIAL.LIB"),
            &raw(b"glow_r")
        ));
        let alternate = raw(b"other.lib");
        assert!(fx_get_material_6400(&mut list, &alternate, &name));
        assert_eq!(list.0, [(archive, name), (alternate, name)]);
        let mut padded = name;
        padded[20] = 1;
        assert!(!fx_get_material_6400(&mut list, &archive, &padded));
    }

    #[test]
    #[should_panic(expected = "0x6400")]
    fn fx_material_6400_unterminated() {
        fx_get_material_6400(
            &mut FxMaterialList::default(),
            &raw(b"material.lib"),
            &[b'x'; 32],
        );
    }

    fn root() -> PathBuf {
        std::env::var_os("FPARKAN_GOG_ROOT")
            .expect("FPARKAN_GOG_ROOT")
            .into()
    }

    fn control(root: &Path, key: &str) -> PreparedComponentControl {
        let vfs = Arc::new(DirectoryVfs::new(root));
        let repository = CachedResourceRepository::new(vfs.clone());
        let prototypes =
            resolve_prototype_all(&repository, vfs.as_ref(), &resource_name(key.as_bytes()))
                .unwrap();
        assert!(!prototypes.is_empty(), "missing prototype {key}");
        let assets = prepare_mission_assets_with_repository(
            &repository,
            &[0..prototypes.len()],
            &prototypes,
        )
        .unwrap();
        assets.object_component_controls[0][0].clone().unwrap()
    }

    #[test]
    #[ignore = "requires GOG data (FPARKAN_GOG_ROOT)"]
    fn s4e_gog_initial_fx_rows_and_effect_wears() {
        let root = root();
        let generator = control(&root, "fr_l_gener");
        assert_eq!(generator.initial_fx_rows.len(), 46);
        assert_eq!(
            generator
                .initial_fx_rows
                .iter()
                .map(|r| r.opcode)
                .collect::<Vec<_>>(),
            [vec![4; 19], vec![5; 3], vec![3; 8], vec![4; 16]].concat()
        );
        assert_eq!(
            generator
                .initial_fx_rows
                .iter()
                .map(|r| r.row_index)
                .collect::<Vec<_>>(),
            (0..46).collect::<Vec<_>>()
        );
        assert_eq!(
            generator.initial_fx_rows[19..22]
                .iter()
                .map(|row| cstr_6400(&row.resource.name, "name"))
                .collect::<Vec<_>>(),
            [
                b"b_sphere_start".as_slice(),
                b"b_sphere_sign".as_slice(),
                b"b_sphere_main".as_slice()
            ]
        );
        let PreparedControlEffectSection::Parsed(rows) = &generator.effect_section else {
            panic!("effect section")
        };
        // Snapshot of prepared rows from d76f2971 before the decoder change.
        assert_eq!(
            rows.iter().map(|row| row.row_index).collect::<Vec<_>>(),
            (0..=18).chain(22..=45).collect::<Vec<_>>()
        );
        let mut builder = EffectWearBuilder::new(&root);
        let mut verify =
            |control: &PreparedComponentControl, list: &mut FxMaterialList, expected: &str| {
                let mut requests = Vec::new();
                builder
                    .component(control, WearManager::Object(0), list, &mut requests)
                    .unwrap();
                let names = requests
                    .iter()
                    .map(|request| {
                        assert_eq!(request.rows.len(), 1);
                        assert!(!request.rows[0].phases.is_empty());
                        String::from_utf8_lossy(&request.rows[0].name).to_ascii_lowercase()
                    })
                    .collect::<Vec<_>>();
                assert_eq!(names.join(" "), expected.to_ascii_lowercase());
            };
        verify(&generator, &mut FxMaterialList::default(),
            "lamp ball_g laser_g_hit glow_g ball_y laser_y_hit glow_y ball_r laser_r_hit glow_r NE_Plzm01_B NE_PFire_B NE_PFire_W build_galo2 cloud_B2_ADD splash6_B ENV_Lightning_B NE_Plzm02_BD NE_Shield2_ADD NE_Shield3 NE_Expl3_B laser_b_hit glow_b glow_w NE_Plzm02_B b_p11 b_p08 b_p13 b_p10");
        let mut list = FxMaterialList::default();
        verify(&control(&root, "fr_l_plant"), &mut list,
            "NE_shield_r NE_shield_w ENV_wave_R lamp ball_g laser_g_hit glow_g ball_r laser_r_hit glow_r ball_y laser_y_hit glow_y b_p08 b_p11 b_p13 b_p10 fire_smoke NE_Plzm01_B NE_PFire_B NE_PFire_W build_galo2 cloud_B2_ADD splash6_B ENV_Lightning_B NE_Plzm02_BD NE_Shield2_ADD NE_Shield3 NE_Expl3_B laser_b_hit glow_b glow_w NE_Plzm02_B");
        let shield = control(&root, "i_fsh_f_03");
        assert_eq!(shield.source.archive.as_str(), "intsys.rlb");
        assert_eq!(shield.source.name.0, b"o_fsh_f_03.ctl");
        assert_eq!(shield.initial_effect_group, None);
        verify(&shield, &mut list, "NE_shield_y ENV_wave_Y");
        let deflector = control(&root, "u_pln_def_a_01");
        assert_eq!(deflector.source.archive.as_str(), "parts.rlb");
        assert_eq!(deflector.source.name.0, b"u_all_def_a_01.ctl");
        verify(&deflector, &mut list, "defl_b");
        let mut list = FxMaterialList::default();
        verify(
            &control(&root, "r_m_01"),
            &mut list,
            "NE_shield_g NE_shield_w ENV_wave_G fire_smoke lamp ball_r glow_r ball_w glow_w dust",
        );
        let gun = control(&root, "e_gun_mc_01");
        assert_eq!(gun.source.name.0, b"o_gun_ma_01.ctl");
        verify(&gun, &mut list, "NE_Gun02 NE_Gun01");
        verify(
            &control(&root, "bl_m_01"),
            &mut FxMaterialList::default(),
            "NE_Laser_R NE_Laser_Y",
        );
    }

    #[test]
    #[ignore = "requires GOG data (FPARKAN_GOG_ROOT)"]
    fn s4e_gog_every_material_ref_resolves_as_wear() {
        use fparkan_nres::{decode, EntryId, ReadProfile};
        use std::collections::HashSet;
        let root = root();
        let mut builder = EffectWearBuilder::new(&root);
        let archive = decode(
            Arc::from(std::fs::read(root.join("effects.rlb")).unwrap()),
            ReadProfile::Compatible,
        )
        .unwrap();
        let mut count = 0;
        for (index, entry) in archive.entries().iter().enumerate() {
            if entry.meta().type_id != u32::from_le_bytes(*b"FXID") {
                continue;
            }
            let document =
                decode_fxid(Arc::from(archive.payload(EntryId(index as u32)).unwrap())).unwrap();
            let mut seen = HashSet::new();
            let expected: Vec<_> = document
                .commands()
                .iter()
                .filter(|command| command.opcode != FxOpcode::Op2)
                .flat_map(|command| &command.resource_refs)
                .filter_map(|reference| {
                    let archive = reference.archive_name().to_ascii_lowercase();
                    let name = reference.resource_name().to_ascii_lowercase();
                    (!archive.is_empty()
                        && !name.is_empty()
                        && seen.insert((archive, name.clone())))
                    .then_some(name)
                })
                .collect();
            let mut list = FxMaterialList::default();
            let mut requests = Vec::new();
            builder
                .effect(
                    &raw(b"effects.rlb"),
                    &raw(entry.name_bytes()),
                    WearManager::Object(0),
                    &mut list,
                    &mut requests,
                )
                .unwrap();
            assert!(requests
                .iter()
                .all(|request| request.rows.len() == 1 && !request.rows[0].phases.is_empty()));
            let actual: Vec<_> = requests
                .iter()
                .map(|request| request.rows[0].name.to_ascii_lowercase())
                .collect();
            assert_eq!(
                actual,
                expected,
                "FXID {}",
                String::from_utf8_lossy(entry.name_bytes())
            );
            count += 1;
        }
        assert_eq!(count, 923);
    }
}
