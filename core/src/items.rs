use std::collections::HashSet;

use crate::blocks::BlockRemap;
use crate::bytes::{DecodeError, Reader, Result, Writer};
use crate::nbt::skip_network_nbt;
use crate::version::ClientVersion;

/// Item identifiers a client version knows, taken from Geyser's runtime item states.
#[derive(Default, Clone)]
pub struct ItemSet {
    names: HashSet<String>,
}

impl ItemSet {
    pub fn from_lines(text: &str) -> Self {
        Self {
            names: text
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
                .collect(),
        }
    }

    pub fn embedded(version: ClientVersion) -> Self {
        let text = match version {
            ClientVersion::V2168 | ClientVersion::V2169 => include_str!("../data/items.26_40.txt"),
            ClientVersion::V2193 => include_str!("../data/items.26_50.txt"),
            ClientVersion::V2225 => include_str!("../data/items.26_60.txt"),
        };
        Self::from_lines(text)
    }

    /// Items outside the vanilla namespace come from plugins and are always kept.
    pub fn knows(&self, name: &str) -> bool {
        !name.starts_with("minecraft:") || self.names.contains(name)
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

/// Drops registry entries the client cannot know and reports the network ids that were removed.
pub fn filter_item_registry(payload: &[u8], known: &ItemSet) -> Result<(Vec<u8>, HashSet<i32>)> {
    let mut r = Reader::new(payload);
    let count = r.var_u32()?;
    let mut kept = Writer::with_capacity(payload.len());
    let mut kept_count = 0u32;
    let mut removed = HashSet::new();

    for _ in 0..count {
        let start = r.position();
        let name = r.string()?;
        let id = r.i16_le()?;
        r.bool()?;
        r.var_i32()?;
        skip_network_nbt(&mut r)?;
        let entry = &payload[start..r.position()];
        if known.knows(name) {
            kept.bytes(entry);
            kept_count += 1;
        } else {
            removed.insert(i32::from(id));
        }
    }

    let mut out = Writer::with_capacity(kept.len() + 8);
    out.var_u32(kept_count);
    out.bytes(kept.as_slice());
    if r.remaining() != 0 {
        return Err(DecodeError::Invalid("trailing registry data"));
    }
    Ok((out.into_vec(), removed))
}

#[derive(Default)]
struct ItemInstance<'a> {
    network_id: i32,
    count: u16,
    aux: u32,
    block_id: i32,
    user_data: &'a [u8],
}

fn read_item<'a>(r: &mut Reader<'a>) -> Result<ItemInstance<'a>> {
    let network_id = r.var_i32()?;
    let count = r.u16_le()?;
    let aux = r.var_u32()?;
    let block_id = r.var_i32()?;
    let len = r.var_u32()? as usize;
    let user_data = r.take(len)?;
    Ok(ItemInstance {
        network_id,
        count,
        aux,
        block_id,
        user_data,
    })
}

fn write_item(w: &mut Writer, item: &ItemInstance<'_>, blocks: &BlockRemap) {
    w.var_i32(item.network_id);
    w.u16_le(item.count);
    w.var_u32(item.aux);
    w.var_i32(blocks.map(item.block_id));
    w.string_bytes(item.user_data);
}

/// Removes creative entries for items the client lacks and remaps block ids inside the rest.
pub fn filter_creative_content(
    payload: &[u8],
    removed: &HashSet<i32>,
    blocks: &BlockRemap,
) -> Result<Vec<u8>> {
    let mut r = Reader::new(payload);
    let mut w = Writer::with_capacity(payload.len());

    let groups = r.var_u32()?;
    w.var_u32(groups);
    for _ in 0..groups {
        w.u8(r.u8()?);
        w.string_bytes(r.string_bytes()?);
        let mut icon = read_item(&mut r)?;
        if removed.contains(&icon.network_id) {
            // Keep group indices stable using Pumpkin's empty item descriptor.
            icon = ItemInstance::default();
        }
        write_item(&mut w, &icon, blocks);
    }

    let entries = r.var_u32()?;
    let mut kept = Writer::with_capacity(payload.len());
    let mut kept_count = 0u32;
    for _ in 0..entries {
        let entry_id = r.var_u32()?;
        let item = read_item(&mut r)?;
        let group = r.var_u32()?;
        if removed.contains(&item.network_id) {
            continue;
        }
        kept.var_u32(entry_id);
        write_item(&mut kept, &item, blocks);
        kept.var_u32(group);
        kept_count += 1;
    }
    w.var_u32(kept_count);
    w.bytes(kept.as_slice());
    w.bytes(r.rest());
    Ok(w.into_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry_entry(w: &mut Writer, name: &str, id: i16) {
        w.string_bytes(name.as_bytes());
        w.bytes(&id.to_le_bytes());
        w.bool(false);
        w.var_i32(2);
        w.bytes(&[10, 0, 0]);
    }

    #[test]
    fn registry_drops_unknown_vanilla_items_only() {
        let known = ItemSet::from_lines("minecraft:apple\n");
        let mut w = Writer::new();
        w.var_u32(3);
        registry_entry(&mut w, "minecraft:apple", 1);
        registry_entry(&mut w, "minecraft:brand_new", 2);
        registry_entry(&mut w, "plugin:thing", 3);
        let (out, removed) = filter_item_registry(w.as_slice(), &known).unwrap();

        let mut expected = Writer::new();
        expected.var_u32(2);
        registry_entry(&mut expected, "minecraft:apple", 1);
        registry_entry(&mut expected, "plugin:thing", 3);
        assert_eq!(out, expected.into_vec());
        assert_eq!(removed, HashSet::from([2]));
    }

    #[test]
    fn removed_group_icon_becomes_empty_without_shifting_group_indices() {
        let packet = [
            2, // groups
            1, 1, b'a', 22, 1, 0, 3, 18, 1, 99, // removed icon with user data
            2, 1, b'b', 20, 1, 0, 0, 18, 0, // retained icon
            1, 7, 20, 1, 0, 0, 18, 0, 1, // entry in second group
        ];
        let remap = BlockRemap::from_pairs(&[9, 0, 0, 0, 4, 0, 0, 0]);
        let out = filter_creative_content(&packet, &HashSet::from([11]), &remap).unwrap();
        assert_eq!(
            out,
            [
                2, 1, 1, b'a', 0, 0, 0, 0, 0, 0, 2, 1, b'b', 20, 1, 0, 0, 8, 0, 1, 7, 20, 1, 0, 0,
                8, 0, 1,
            ]
        );
    }

    #[test]
    fn creative_entries_for_removed_items_are_dropped() {
        let remap = BlockRemap::from_pairs(&[9, 0, 0, 0, 4, 0, 0, 0]);
        let mut w = Writer::new();
        w.var_u32(0);
        w.var_u32(2);
        for (entry, item, block) in [(1u32, 10i32, 0i32), (2, 11, -1)] {
            w.var_u32(entry);
            w.var_i32(item);
            w.u16_le(1);
            w.var_u32(0);
            w.var_i32(if item == 10 {
                block
            } else {
                i32::from_le_bytes([9, 0, 0, 0])
            });
            w.var_u32(0);
            w.var_u32(0);
        }
        let removed = HashSet::from([11]);
        let out = filter_creative_content(w.as_slice(), &removed, &remap).unwrap();

        let mut expected = Writer::new();
        expected.var_u32(0);
        expected.var_u32(1);
        expected.var_u32(1);
        expected.var_i32(10);
        expected.u16_le(1);
        expected.var_u32(0);
        expected.var_i32(0);
        expected.var_u32(0);
        expected.var_u32(0);
        assert_eq!(out, expected.into_vec());
    }
}
