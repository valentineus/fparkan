use crate::{read_u32, MshError};

/// Raw bounds fields from the Res2 model header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Res2BoundsHeader {
    /// Eight corner triples at offsets 0x00 through 0x5f, in source order.
    pub corners: [[u32; 3]; 8],
    /// Seven words at offsets 0x70 through 0x8b, in source order.
    pub extents: [u32; 7],
}

impl Res2BoundsHeader {
    /// Reads the bounds fields of a Res2 header, preserving every bit.
    ///
    /// The sphere at offsets 0x60 through 0x6f belongs to the model's
    /// bounding-sphere fields. Any following slot bytes are left uninterpreted.
    ///
    /// # Errors
    /// Returns an error when the 0x8c-byte header is incomplete.
    pub fn from_res2_header(bytes: &[u8]) -> Result<Self, MshError> {
        if bytes.len() < 0x8c {
            return Err(MshError::InvalidGeometry(format!(
                "invalid Res2 header size: {}, expected at least 140 bytes",
                bytes.len()
            )));
        }
        let mut corners = [[0; 3]; 8];
        for (corner, words) in corners.iter_mut().enumerate() {
            for (axis, word) in words.iter_mut().enumerate() {
                *word = read_u32(bytes, corner * 12 + axis * 4)?;
            }
        }
        let mut extents = [0; 7];
        for (index, word) in extents.iter_mut().enumerate() {
            *word = read_u32(bytes, 0x70 + index * 4)?;
        }
        Ok(Self { corners, extents })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_raw_words_and_ignores_sphere_and_slots() {
        let mut bytes = [0xa5; 0x8c + 68];
        let corners: [[u32; 3]; 8] =
            std::array::from_fn(|i| std::array::from_fn(|j| 0x3f80_0000 + (3 * i + j) as u32));
        let mut extents = [0; 7];
        extents.copy_from_slice(&[
            0x7f81_2345,
            0x8000_0000,
            0xffc1_2345,
            1,
            0,
            0x7f80_0000,
            0xffff_ffff,
        ]);
        for (i, word) in corners.iter().flatten().chain(&extents).enumerate() {
            let offset = if i < 24 { i * 4 } else { 0x70 + (i - 24) * 4 };
            bytes[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        }
        let header = Res2BoundsHeader::from_res2_header(&bytes).unwrap();
        assert_eq!(header.corners, corners);
        assert_eq!(header.extents, extents);
        assert_eq!(
            Res2BoundsHeader::from_res2_header(&bytes[..0x8c]).unwrap(),
            header
        );
    }

    #[test]
    fn rejects_every_incomplete_header() {
        let bytes = [0; 0x8c];
        for size in 0..0x8c {
            let error = Res2BoundsHeader::from_res2_header(&bytes[..size]).unwrap_err();
            assert!(matches!(error, MshError::InvalidGeometry(_)));
            assert!(error.to_string().contains(&size.to_string()));
        }
    }

    #[test]
    #[ignore = "requires the licensed GOG model archives"]
    fn authored_headers_match_raw_fields() {
        use fparkan_nres::{decode, ReadProfile};
        use std::path::PathBuf;
        use std::sync::Arc;

        let root = std::env::var_os("FPARKAN_GOG_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
        let cases = [
            ("bases.rlb", "r_m_01.msh", 0x42b2_6805_5e44_185f_u64),
            ("turrets.rlb", "o_tur_ma_02.msh", 0xf5fd_6f46_9ddb_c42b),
            ("guns.rlb", "o_gun_ma_01.msh", 0x5740_be85_a7a3_8959),
            ("guns.rlb", "o_gun_ma_09.msh", 0x6c93_f35d_28fe_1ceb),
        ];
        for (archive, model, expected_digest) in cases {
            let bytes = std::fs::read(root.join(archive)).unwrap();
            let archive_data = decode(Arc::from(bytes), ReadProfile::Compatible).unwrap();
            let model_id = archive_data.find(model).expect(model);
            let model_data = decode(
                Arc::from(archive_data.payload(model_id).unwrap()),
                ReadProfile::Compatible,
            )
            .unwrap();
            let res2 = model_data
                .payload(model_data.find_type(2).expect("Res2"))
                .unwrap();

            // FNV-1a over the authored corners and extents, extracted independently.
            let digest = res2[..0x60]
                .iter()
                .chain(&res2[0x70..0x8c])
                .fold(0xcbf2_9ce4_8422_2325_u64, |hash, &byte| {
                    (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
                });
            assert_eq!(digest, expected_digest, "{archive}/{model}");
            let header = Res2BoundsHeader::from_res2_header(res2).unwrap();
            let asset = crate::validate_msh(&crate::decode_msh(&model_data).unwrap()).unwrap();
            assert_eq!(
                asset.res2_bounds.as_ref(),
                Some(&header),
                "{archive}/{model}"
            );
            for (word, raw) in header.corners.iter().flatten().chain(&header.extents).zip(
                res2[..0x60]
                    .chunks_exact(4)
                    .chain(res2[0x70..0x8c].chunks_exact(4)),
            ) {
                assert_eq!(
                    *word,
                    u32::from_le_bytes(raw.try_into().unwrap()),
                    "{archive}/{model}"
                );
            }
        }
    }
}
