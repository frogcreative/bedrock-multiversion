use crate::Action;
use crate::blocks::BlockRemap;
use crate::bytes::{DecodeError, Reader, Result, Writer};

const SUBCHUNK_VERSION: u8 = 9;
const BLOCKS_PER_SUBCHUNK: usize = 4096;

/// Rewrites a LevelChunk packet for an older client.
///
/// Block palettes are remapped to ids the client knows. Chunks that use the blob cache cannot be
/// remapped because their sub-chunk data travels separately, so only the layout is adjusted.
pub fn translate_level_chunk(
    payload: &[u8],
    strip_biome_update: bool,
    blocks: &BlockRemap,
) -> Result<Action> {
    let mut r = Reader::new(payload);
    r.var_i32()?;
    r.var_i32()?;
    r.var_i32()?;
    let sub_chunks = r.var_u32()?;
    if r.bool()? {
        r.var_i32()?;
    }
    let cached = r.bool()?;
    let blobs = r.var_u32()? as usize;
    r.skip(blobs.checked_mul(8).ok_or(DecodeError::Eof)?)?;
    let header_end = r.position();
    let data_len = r.var_u32()? as usize;
    let data = r.take(data_len)?;
    let tail = r.rest();

    let remapped = if cached || blocks.is_empty() {
        None
    } else {
        Some(remap_sub_chunks(data, sub_chunks, blocks)?)
    };
    let tail = if strip_biome_update && !tail.is_empty() {
        &tail[..tail.len() - 1]
    } else {
        tail
    };
    if remapped.is_none() && tail.len() == r.rest().len() {
        return Ok(Action::Keep);
    }

    let data = remapped.as_deref().unwrap_or(data);
    let mut w = Writer::with_capacity(payload.len());
    w.bytes(&payload[..header_end]);
    w.var_u32(data.len() as u32);
    w.bytes(data);
    w.bytes(tail);
    Ok(Action::Replace(w.into_vec()))
}

fn remap_sub_chunks(data: &[u8], count: u32, blocks: &BlockRemap) -> Result<Vec<u8>> {
    let mut r = Reader::new(data);
    let mut w = Writer::with_capacity(data.len());
    for _ in 0..count {
        let version = r.u8()?;
        if version != SUBCHUNK_VERSION {
            return Err(DecodeError::Invalid("unsupported sub-chunk version"));
        }
        let storages = r.u8()?;
        let y = r.u8()?;
        w.u8(version);
        w.u8(storages);
        w.u8(y);
        for _ in 0..storages {
            remap_storage(&mut r, &mut w, blocks)?;
        }
    }
    w.bytes(r.rest());
    Ok(w.into_vec())
}

fn remap_storage(r: &mut Reader<'_>, w: &mut Writer, blocks: &BlockRemap) -> Result<()> {
    let header = r.u8()?;
    w.u8(header);
    let bits = usize::from(header >> 1);
    if bits == 0 {
        let id = r.var_i32()?;
        w.var_i32(blocks.map(id));
        return Ok(());
    }
    if bits > 16 {
        return Err(DecodeError::Invalid("palette bits per block out of range"));
    }
    let words = BLOCKS_PER_SUBCHUNK.div_ceil(32 / bits);
    w.bytes(r.take(words * 4)?);
    let len = r.var_i32()?;
    let len = usize::try_from(len)
        .ok()
        .filter(|len| *len <= BLOCKS_PER_SUBCHUNK)
        .ok_or(DecodeError::Invalid("palette length out of range"))?;
    w.var_i32(len as i32);
    for _ in 0..len {
        let id = r.var_i32()?;
        w.var_i32(blocks.map(id));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk_packet(palette: &[i32], cached: bool, biome_update: bool) -> Vec<u8> {
        let mut data = Writer::new();
        data.bytes(&[SUBCHUNK_VERSION, 1, 0xff]);
        data.u8(2 << 1 | 1);
        for _ in 0..BLOCKS_PER_SUBCHUNK.div_ceil(16) {
            data.bytes(&[0, 0, 0, 0]);
        }
        data.var_i32(palette.len() as i32);
        for id in palette {
            data.var_i32(*id);
        }
        data.bytes(&[0xaa, 0xbb]);

        let mut w = Writer::new();
        w.var_i32(3);
        w.var_i32(-4);
        w.var_i32(0);
        w.var_u32(1);
        w.bool(false);
        w.bool(cached);
        w.var_u32(0);
        w.var_u32(data.len() as u32);
        w.bytes(data.as_slice());
        if biome_update {
            w.bool(false);
        }
        w.into_vec()
    }

    #[test]
    fn palette_entries_are_remapped_and_length_recomputed() {
        let remap = BlockRemap::from_pairs(&[
            100, 0, 0, 0, 7, 0, 0, 0, // 100 -> 7
        ]);
        let packet = chunk_packet(&[1, 100, 100000], false, true);
        let action = translate_level_chunk(&packet, false, &remap).unwrap();
        assert_eq!(
            action,
            Action::Replace(chunk_packet(&[1, 7, 100000], false, true))
        );
    }

    #[test]
    fn biome_update_flag_is_stripped_for_older_clients() {
        let remap = BlockRemap::from_pairs(&[]);
        let packet = chunk_packet(&[1], false, true);
        let action = translate_level_chunk(&packet, true, &remap).unwrap();
        assert_eq!(action, Action::Replace(chunk_packet(&[1], false, false)));
    }

    #[test]
    fn untouched_chunks_are_kept() {
        let remap = BlockRemap::from_pairs(&[]);
        let packet = chunk_packet(&[1], false, true);
        assert_eq!(
            translate_level_chunk(&packet, false, &remap).unwrap(),
            Action::Keep
        );
    }

    #[test]
    fn cached_chunks_keep_their_palette() {
        let remap = BlockRemap::from_pairs(&[100, 0, 0, 0, 7, 0, 0, 0]);
        let packet = chunk_packet(&[100], true, true);
        assert_eq!(
            translate_level_chunk(&packet, false, &remap).unwrap(),
            Action::Keep
        );
    }
}
