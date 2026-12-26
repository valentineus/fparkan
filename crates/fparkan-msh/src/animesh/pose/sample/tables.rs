use super::{NodeSampleAuthor, NodeSampleKey, NodeSampleSource};
use crate::{node38_metadata, ModelAnimation, ModelAsset, NodeId};

impl ModelAsset {
    /// Borrows this model's authored AniMesh sampling data.
    #[must_use]
    pub fn pose_source(&self) -> Option<NodeSampleInput<'_>> {
        let animation = self.animation.as_ref()?;
        if self.node_stride != 38 || animation.keys.rotation_words.is_none() {
            return None;
        }
        Some(NodeSampleInput(Input::Model {
            model: self,
            animation,
        }))
    }
}

#[cfg(test)]
pub(in crate::animesh::pose) fn licensed_samples(
    root: &std::path::Path,
    archive: &str,
    resource: &[u8],
) -> ModelAsset {
    use fparkan_nres::{decode, ReadProfile};
    use std::sync::Arc;

    let archive = decode(
        Arc::from(std::fs::read(root.join(archive)).unwrap()),
        ReadProfile::Compatible,
    )
    .unwrap();
    let model = decode(
        Arc::from(
            archive
                .payload(archive.find_bytes(resource).unwrap())
                .unwrap(),
        ),
        ReadProfile::Compatible,
    )
    .unwrap();
    let document = crate::decode_msh(&model).unwrap();
    crate::validate_msh(&document).unwrap()
}

/// A borrowed AniMesh key source from a validated model or explicit raw records.
#[derive(Clone, Copy, Debug)]
pub struct NodeSampleInput<'a>(Input<'a>);

#[derive(Clone, Copy, Debug)]
enum Input<'a> {
    Records(NodeSampleSource<'a>),
    Model {
        model: &'a ModelAsset,
        animation: &'a ModelAnimation,
    },
}

impl<'a> From<NodeSampleSource<'a>> for NodeSampleInput<'a> {
    fn from(source: NodeSampleSource<'a>) -> Self {
        Self(Input::Records(source))
    }
}

impl NodeSampleInput<'_> {
    pub(super) fn author(self, node: u32) -> Option<NodeSampleAuthor> {
        match self.0 {
            Input::Records(source) => source.authors.get(node as usize).copied(),
            Input::Model { model, .. } => {
                let author = node38_metadata(model, NodeId(node))?;
                Some(NodeSampleAuthor {
                    map_start: author.anim_map_start,
                    last_key: author.fallback_key,
                })
            }
        }
    }

    pub(super) fn frame_count(self) -> u32 {
        match self.0 {
            Input::Records(source) => source.frame_count,
            Input::Model { animation, .. } => animation.frame_count,
        }
    }

    pub(super) fn mapped_key(self, index: usize) -> Option<u16> {
        let frame_map = match self.0 {
            Input::Records(source) => source.frame_map,
            Input::Model { animation, .. } => &animation.frame_map,
        };
        frame_map.get(index).copied()
    }

    pub(super) fn key(self, index: usize) -> Option<NodeSampleKey> {
        match self.0 {
            Input::Records(source) => source.keys.get(index).copied(),
            Input::Model { animation, .. } => {
                let key = animation.keys().get(index)?;
                Some(NodeSampleKey {
                    position: key.pose.translation.map(f32::to_bits),
                    frame: key.time.0.to_bits(),
                    rotation: *animation.keys.rotation_words.as_ref()?.get(index)?,
                })
            }
        }
    }
}
