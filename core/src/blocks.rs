use std::collections::HashMap;

use crate::version::ClientVersion;

/// Maps block network ids that the client's version does not know onto ones it does.
#[derive(Default, Clone)]
pub struct BlockRemap {
    map: HashMap<i32, i32>,
}

impl BlockRemap {
    pub fn from_pairs(bytes: &[u8]) -> Self {
        let map = bytes
            .as_chunks::<8>()
            .0
            .iter()
            .map(|pair| {
                let from = i32::from_le_bytes([pair[0], pair[1], pair[2], pair[3]]);
                let to = i32::from_le_bytes([pair[4], pair[5], pair[6], pair[7]]);
                (from, to)
            })
            .collect();
        Self { map }
    }

    pub fn embedded(version: ClientVersion) -> Self {
        let bytes: &[u8] = match version {
            ClientVersion::V2168 | ClientVersion::V2169 => {
                &include_bytes!("../data/block_remap.26_40.bin")[..]
            }
            ClientVersion::V2193 => &include_bytes!("../data/block_remap.26_50.bin")[..],
            ClientVersion::V2225 => &include_bytes!("../data/block_remap.26_60.bin")[..],
        };
        Self::from_pairs(bytes)
    }

    pub fn map(&self, id: i32) -> i32 {
        self.map.get(&id).copied().unwrap_or(id)
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_tables_load() {
        for version in ClientVersion::ALL {
            assert!(!BlockRemap::embedded(version).is_empty());
        }
    }

    #[test]
    fn unknown_ids_pass_through() {
        let remap = BlockRemap::from_pairs(&[1, 0, 0, 0, 2, 0, 0, 0]);
        assert_eq!(remap.map(1), 2);
        assert_eq!(remap.map(7), 7);
    }
}
