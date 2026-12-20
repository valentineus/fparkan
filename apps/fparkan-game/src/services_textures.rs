//! The services.dll texture-group calls into layer 1 of the engine.

use std::{collections::BTreeMap, sync::Arc};

use fparkan_path::{normalize_relative, PathPolicy};
use fparkan_render_vulkan::VulkanSmokeRenderer;
use fparkan_vfs::Vfs;

use super::world3d_system::NgiCalls;

// Temporary string storage for the callers' names, whose original addresses
// Ngi32 does not retain. Keep the CFG spelling through the Ngi32 boundary.
const NAME_LOCAL: u32 = 0x0019_c000;

#[derive(Default)]
pub(super) struct ServicesTextures {
    // services object +0x04, group pointers in insertion order. Group +0x14
    // and services +0x44 are ordered by 0xec70 (byte comparison, then length).
    groups: Vec<BTreeMap<Vec<u8>, u32>>,
    libraries: BTreeMap<Vec<u8>, u32>,
    missing: u32, // +0x54
}

#[derive(Clone, Copy)]
enum Value<'a> {
    Integer(u32),
    String(&'a [u8]),
}

fn trim(bytes: &[u8]) -> &[u8] {
    bytes.trim_ascii()
}

fn field(line: &[u8]) -> Option<(&[u8], &[u8])> {
    let split = line.iter().position(|&byte| byte == b'=')?;
    let (key, value) = (trim(&line[..split]), trim(&line[split + 1..]));
    if key.is_empty() || key.iter().any(|byte| byte.is_ascii_whitespace()) {
        return None;
    }
    Some((key, value))
}

fn value(bytes: &[u8]) -> Option<Value<'_>> {
    if let Some(string) = bytes
        .strip_prefix(b"\"")
        .and_then(|s| s.strip_suffix(b"\""))
    {
        if !string.contains(&b'"') && !string.contains(&0) {
            return Some(Value::String(string));
        }
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    text.parse::<u32>()
        .or_else(|_| text.parse::<i32>().map(|number| number as u32))
        .ok()
        .map(Value::Integer)
}

fn comment_start(line: &[u8]) -> usize {
    let mut quoted = false;
    for (index, &byte) in line.iter().enumerate() {
        if byte == b'"' {
            quoted = !quoted;
        } else if byte == b'#' && !quoted {
            return index;
        }
    }
    line.len()
}

fn cfg_error(line: &[u8]) -> String {
    format!(
        "services.dll RVA 0x92a0: unsupported texture group field {:?}",
        String::from_utf8_lossy(line)
    )
}

fn descriptor<'a>(lines: &[&'a [u8]], name: &[u8]) -> Option<Value<'a>> {
    lines
        .iter()
        .filter_map(|line| field(line))
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .and_then(|(_, bytes)| value(bytes))
}

// services.dll RVA 0xa7f0, caller stand-in for dispatch to library +0xc.
pub(super) fn entry_a7f0(
    renderer: &mut impl NgiCalls,
    tag: u32,
    number: u32,
    name: &[u8],
    library: u32,
) -> Result<u32, String> {
    match tag {
        1 => Ok(number),
        4 if library != 0 => {
            let mut string = name.to_vec();
            string.push(0);
            renderer.ngi_map_module(NAME_LOCAL, Arc::from(string))?;
            let index =
                renderer.ngi_library_find_0c(library, NAME_LOCAL, "services.dll RVA 0xa80d");
            let unmapped = renderer.ngi_unmap_module(NAME_LOCAL);
            index.and_then(|index| unmapped.map(|()| index))
        }
        _ => Ok(u32::MAX),
    }
}

impl ServicesTextures {
    // services.dll RVA 0x92a0, caller stand-in for type-1 resource objects.
    // Project only the witnessed data in the CFG, preserving raw keys, strings
    // and the order of objects and fields. Other resource types are ignored.
    pub(super) fn load_cfg(
        &mut self,
        renderer: &mut impl NgiCalls,
        vfs: &dyn Vfs,
        path: &str,
    ) -> Result<(), String> {
        let path = normalize_relative(path.as_bytes(), PathPolicy::StrictLegacy)
            .map_err(|error| format!("services.dll RVA 0x92a0: {path}: {error}"))?;
        let bytes = vfs
            .read(&path)
            .map_err(|error| format!("services.dll RVA 0x92a0: {}: {error}", path.as_str()))?;
        let mut lines = bytes
            .split(|&byte| byte == b'\n')
            .map(|line| trim(&line[..comment_start(line)]))
            .filter(|line| !line.is_empty());
        while let Some(line) = lines.next() {
            let mut words = line.split(|byte| byte.is_ascii_whitespace());
            if !words
                .next()
                .is_some_and(|word| word.eq_ignore_ascii_case(b"object"))
            {
                continue;
            }
            let mut group = Vec::new();
            let mut ended = false;
            for line in lines.by_ref() {
                if line.eq_ignore_ascii_case(b"end") {
                    ended = true;
                    break;
                }
                group.push(line);
            }
            if matches!(descriptor(&group, b"desc"), Some(Value::String(kind)) if kind.eq_ignore_ascii_case(b"resource"))
                && matches!(descriptor(&group, b"type"), Some(Value::Integer(1)))
            {
                if !ended || words.filter(|word| !word.is_empty()).count() != 1 {
                    return Err(cfg_error(line));
                }
                self.load_group_92a0(renderer, &group)?;
            }
        }
        Ok(())
    }

    fn load_group_92a0(
        &mut self,
        renderer: &mut impl NgiCalls,
        lines: &[&[u8]],
    ) -> Result<(), String> {
        let Some(Value::String(name)) = descriptor(lines, b"library") else {
            return Err(cfg_error(b"library"));
        };
        let flags = if matches!(descriptor(lines, b"libtype"), Some(Value::String(kind)) if kind.eq_ignore_ascii_case(b"single"))
        {
            8
        } else {
            0
        };
        let fields = lines
            .iter()
            .map(|line| {
                let (key, bytes) = field(line).ok_or_else(|| cfg_error(line))?;
                let data = value(bytes).ok_or_else(|| cfg_error(line))?;
                Ok((key, data))
            })
            .collect::<Result<Vec<_>, String>>()?;
        // services.dll RVA 0x964e, 0x90a0: key lookup precedes resource open.
        if !self.libraries.contains_key(name) {
            let mut string = name.to_vec();
            string.push(0);
            renderer.ngi_map_module(NAME_LOCAL, Arc::from(string))?;
            let library = renderer.ngi_open_res_file_ex_11a80(NAME_LOCAL, flags);
            let unmapped = renderer.ngi_unmap_module(NAME_LOCAL);
            let library = library?;
            if library != 0 {
                self.libraries.insert(name.to_vec(), library);
            }
            unmapped?;
        }
        let Some(&library) = self.libraries.get(name) else {
            return Ok(());
        };

        // Store even a partial group so the error path can release its objects.
        self.groups.push(BTreeMap::new());
        let group = self.groups.last_mut().expect("new texture group");
        for (key, data) in fields {
            if [b"desc".as_slice(), b"type", b"library", b"libtype"]
                .iter()
                .any(|name| key.eq_ignore_ascii_case(name))
            {
                continue;
            }
            let index = match data {
                Value::Integer(number) => entry_a7f0(renderer, 1, number, b"", library)?,
                Value::String(name) => entry_a7f0(renderer, 4, 0, name, library)?,
            };
            if index == u32::MAX || renderer.ngi_services_renderer()? == 0 {
                continue;
            }
            // services.dll RVA 0x9942, 0x9953 and 0x9962.
            let src = renderer.ngi_library_data_18(library, index, 1, "services.dll RVA 0x993c")?;
            let size = renderer.ngi_library_size_10(library, index, "services.dll RVA 0x9945")?;
            let flags = size | 0x0040_0000;
            let texture = renderer.ngi_create_texture_38(src, flags, 0)?;
            if texture == 0 {
                continue;
            }
            // 0x997b: assigning a repeated key does not release the old value.
            group.insert(key.to_vec(), texture);
            let view = renderer
                .ngi_word(library + 8)
                .ok_or("services.dll RVA 0x9942: missing library view")?;
            let row = renderer
                .ngi_word(texture + 0x58)
                .ok_or("services.dll RVA 0x9962: missing texture format row")?;
            let offset = src.wrapping_sub(view);
            let key = String::from_utf8_lossy(key);
            eprintln!(
                "ngi32_coverage services_texture key={key} entry={index} offset=0x{offset:08x} flags=0x{flags:08x} texture=0x{texture:08x} row={row}"
            );
        }
        Ok(())
    }

    // services.dll RVA 0xa350, caller stand-in: first containing group wins.
    pub(super) fn texture_a350(&self, key: &[u8]) -> u32 {
        self.groups
            .iter()
            .find_map(|group| group.get(key).copied())
            .unwrap_or(self.missing)
    }

    // iron3d.dll caller stand-in, atlas lookups at RVAs 0x3f0d0, 0x3f6a0
    // and 0x739a0 are bound to their existing screen-space materials.
    pub(super) fn bind(
        &self,
        renderer: &mut VulkanSmokeRenderer,
        pending: &[(usize, &[u8])],
    ) -> Result<(), String> {
        let mut bindings = Vec::with_capacity(pending.len());
        for &(material, key) in pending {
            let texture = self.texture_a350(key);
            let key = String::from_utf8_lossy(key);
            if texture == 0 {
                return Err(format!("services.dll RVA 0xa350: missing texture {key}"));
            }
            if [
                renderer.ngi_word(texture + 0x3c),
                renderer.ngi_word(texture + 0x40),
            ] != [Some(256); 2]
            {
                return Err(format!(
                    "services.dll RVA 0xa350: unexpected extent for {key}"
                ));
            }
            bindings.push((material, 0, texture));
            eprintln!("ngi32_coverage services_texture_binding key={key} material={material} texture=0x{texture:08x}");
        }
        renderer
            .bind_ngi_textures(&bindings)
            .map_err(|error| error.to_string())?;
        eprintln!(
            "ngi32_coverage services_textures groups={} textures={} bound_slots={} libraries={}",
            self.groups.len(),
            self.groups.iter().map(BTreeMap::len).sum::<usize>(),
            bindings.len(),
            self.libraries.len()
        );
        Ok(())
    }

    // services.dll RVAs 0xa1d0, 0xa8c0, 0x7e40 and 0xa2b5, caller stand-in.
    // Groups in insertion order, each group and the library map in key order.
    pub(super) fn release(&mut self, renderer: &mut impl NgiCalls) -> Result<(), String> {
        let mut error = None;
        let mut count = 0;
        for group in self.groups.drain(..) {
            for (key, texture) in group {
                if texture == 0 {
                    continue;
                }
                match renderer.ngi_texture_release_04(texture, "services.dll RVA 0x7e87") {
                    Ok(refs) => {
                        count += 1;
                        let key = String::from_utf8_lossy(&key);
                        eprintln!("ngi32_coverage services_texture_release key={key} texture=0x{texture:08x} refs={refs}");
                    }
                    Err(err) => {
                        error.get_or_insert(err);
                    }
                }
            }
        }
        let mut libraries = 0;
        for (_, library) in std::mem::take(&mut self.libraries) {
            match renderer.ngi_library_release_04(library, "services.dll RVA 0xa2b3") {
                Ok(_) => libraries += 1,
                Err(err) => {
                    error.get_or_insert(err);
                }
            }
        }
        eprintln!("ngi32_coverage services_texture_releases count={count} libraries={libraries}");
        error.map_or(Ok(()), Err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world3d_system::world3d_textures_tests::FakeNgi;

    #[test]
    fn services_lookup_and_release_order() {
        let mut services = ServicesTextures {
            groups: vec![
                BTreeMap::from([
                    (b"ICONS".to_vec(), 1),
                    (b"icons".to_vec(), 2),
                    (b"page1".to_vec(), 3),
                    (b"null".to_vec(), 0),
                ]),
                BTreeMap::from([(b"icons".to_vec(), 4), (b"null".to_vec(), 5)]),
            ],
            libraries: BTreeMap::new(),
            missing: 0x1234_5678,
        };
        for (key, texture) in [
            (b"ICONS".as_slice(), 1),
            (b"icons", 2),
            (b"page1", 3),
            (b"null", 0),
        ] {
            assert_eq!(services.texture_a350(key), texture);
        }
        for key in [b"Icons".as_slice(), b"page", b"page10", b"zzzzz", b""] {
            assert_eq!(services.texture_a350(key), 0x1234_5678);
        }
        // services 0x7e40 skips NULL between ordered keys.
        services.groups = vec![BTreeMap::from([
            (b"z".to_vec(), 3),
            (b"m".to_vec(), 0),
            (b"a".to_vec(), 1),
        ])];
        let mut ngi = FakeNgi::default();
        services.release(&mut ngi).unwrap();
        assert_eq!(
            ngi.released
                .iter()
                .map(|(texture, _)| *texture)
                .collect::<Vec<_>>(),
            [1, 3]
        );
        assert!(services.groups.is_empty());
    }
}
