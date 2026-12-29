//! Changes to world and entity packets introduced in protocol 2225.
use crate::bytes::{DecodeError, Reader, Result, Writer};
use crate::{Action, BlockRemap, ClientVersion, ConnectionState, ids, nbt, stacks};

fn block_pos(r: &mut Reader<'_>) -> Result<()> {
    for _ in 0..3 {
        r.var_i32()?;
    }
    Ok(())
}

pub fn start_game(payload: &[u8], version: ClientVersion) -> Result<Action> {
    let mut r = Reader::new(payload);
    r.var_i64()?; // unique ID
    r.var_u64()?; // runtime ID
    r.var_i32()?; // game mode
    r.skip(12 + 8)?; // position, pitch and yaw
    r.skip(8 + 2)?; // seed and biome type
    r.string_bytes()?;
    r.var_i32()?; // dimension
    r.var_i32()?; // generator
    r.var_i32()?; // world game mode
    r.bool()?;
    r.var_i32()?; // difficulty
    block_pos(&mut r)?;
    r.bool()?; // achievements disabled
    r.var_i32()?; // editor world type
    r.skip(2)?; // created in editor, exported from editor
    let migration = r.position();
    r.u8()?;
    r.var_i32()?; // day cycle stop time must follow the migration byte
    r.var_u32()?; // education offer
    r.bool()?;
    r.string_bytes()?;
    r.skip(8 + 3)?; // weather and multiplayer flags
    r.var_i32()?;
    r.var_i32()?;
    r.skip(2)?;
    for _ in 0..r.var_u32()? {
        r.string_bytes()?;
        r.bool()?;
        match r.var_u32()? {
            0 => {}
            1 => r.skip(1)?,
            2 => {
                r.var_u32()?;
            }
            3 => r.skip(4)?,
            _ => return Err(DecodeError::Invalid("unknown game rule")),
        }
    }
    let experiments = u32::from_le_bytes(r.take(4)?.try_into().unwrap());
    for _ in 0..experiments {
        r.string_bytes()?;
        r.bool()?;
    }
    r.skip(1 + 3 + 4 + 10)?; // experiment flag, permissions, simulation distance and locks
    r.string_bytes()?; // game version
    r.skip(9)?;
    r.string_bytes()?;
    r.string_bytes()?;
    r.skip(3)?;
    r.var_i32()?; // editor policy
    r.bool()?;
    for _ in 0..3 {
        r.string_bytes()?;
    } // level, world and template
    r.bool()?;
    r.var_i32()?;
    r.skip(9)?;
    r.var_i32()?; // enchantment seed
    let definitions = r.position();
    let excluded = match version {
        ClientVersion::V2168 | ClientVersion::V2169 => {
            include_str!("../data/excluded_blocks.26_40.txt")
        }
        ClientVersion::V2193 => include_str!("../data/excluded_blocks.26_50.txt"),
        ClientVersion::V2225 => include_str!("../data/excluded_blocks.26_60.txt"),
    };
    let mut kept = Writer::new();
    let mut count = 0;
    for _ in 0..r.var_u32()? {
        let start = r.position();
        let name = r.string()?;
        nbt::skip_network_nbt(&mut r)?;
        if !excluded.lines().any(|block| block == name) {
            kept.bytes(&payload[start..r.position()]);
            count += 1;
        }
    }
    let mut out = Writer::with_capacity(payload.len());
    out.bytes(&payload[..migration]);
    let omit = usize::from(version.predates(2225));
    out.bytes(&payload[migration + omit..definitions]);
    out.var_u32(count);
    out.bytes(kept.as_slice());
    out.bytes(r.rest());
    Ok(if out.as_slice() == payload {
        Action::Keep
    } else {
        Action::Replace(out.into_vec())
    })
}

// Read enough of Pumpkin's Skin to locate the next PlayerList entry.
fn skin_after_id(r: &mut Reader<'_>) -> Result<()> {
    r.string_bytes()?; // resource patch
    r.skip(8)?;
    r.string_bytes()?; // image
    for _ in 0..r.var_u32()? {
        r.skip(8)?;
        r.string_bytes()?;
        r.var_u32()?;
        r.skip(4)?;
        r.var_u32()?;
    }
    r.skip(8)?; // cape dimensions
    for _ in 0..6 {
        r.string_bytes()?; // cape, geometry, engine version, animation, cape ID, full ID
    }
    r.skip(5)?; // arm size and color
    for _ in 0..r.var_u32()? {
        r.string_bytes()?;
        r.skip(4 + 16 + 1)?; // type, pack UUID, default
        r.string_bytes()?;
    }
    for _ in 0..r.var_u32()? {
        r.string_bytes()?;
        r.skip(16)?; // four tints
    }
    r.skip(5)?; // flags
    r.string_bytes()?; // trusted
    r.string_bytes()?; // profile hash
    Ok(())
}

pub fn player_list(payload: &[u8]) -> Result<Action> {
    let mut r = Reader::new(payload);
    let count = r.var_u32()?;
    let mut out = None;
    for _ in 0..count {
        match (r.var_u32()?, r.u8()?) {
            (0, 1) => {
                r.skip(16)?; // remove by UUID
                continue;
            }
            (1, 0) => {}
            _ => return Err(DecodeError::Invalid("unknown player list action")),
        }
        r.skip(16)?;
        r.var_i64()?;
        r.string_bytes()?; // username
        r.string_bytes()?; // XUID
        let start = r.position();
        r.string_bytes()?; // PlayFab ID
        let end = r.position();
        r.string_bytes()?; // platform chat ID
        r.skip(4)?;
        r.string_bytes()?; // skin ID
        // 2193 carries the PlayFab ID inside the skin, immediately after its ID.
        let bytes = out.get_or_insert_with(|| payload.to_vec());
        bytes[start..r.position()].rotate_left(end - start);
        skin_after_id(&mut r)?;
        r.skip(3 + 4)?; // teacher, host, sub-client and color
    }
    Ok(out.map_or(Action::Keep, Action::Replace))
}

fn actor_data(r: &mut Reader<'_>) -> Result<()> {
    for _ in 0..r.var_u32()? {
        r.var_u32()?; // metadata key
        let kind = r.var_u32()?;
        if u32::from(r.u8()?) != kind {
            return Err(DecodeError::Invalid("actor metadata type mismatch"));
        }
        match kind {
            0 => r.skip(1)?,
            1 => r.skip(2)?,
            2 => {
                r.var_i32()?;
            }
            3 => r.skip(4)?,
            4 => {
                r.string_bytes()?;
            }
            5 => nbt::skip_network_nbt(r)?,
            6 => block_pos(r)?,
            7 => {
                r.var_i64()?;
            }
            8 => r.skip(12)?,
            _ => return Err(DecodeError::Invalid("unknown actor metadata type")),
        }
    }
    for _ in 0..r.var_u32()? {
        r.var_u32()?;
        r.var_i32()?;
    }
    for _ in 0..r.var_u32()? {
        r.var_u32()?;
        r.skip(4)?;
    }
    Ok(())
}

fn links_and_passenger(r: &mut Reader<'_>, omit: bool) -> Result<usize> {
    for _ in 0..r.var_u32()? {
        r.var_i64()?;
        r.var_i64()?;
        r.skip(3 + 4)?; // link type, two flags and angular velocity
    }
    passenger(r, omit)
}

// 2225 has the optional passenger but lacks the block type and pack UUID.
fn passenger(r: &mut Reader<'_>, omit: bool) -> Result<usize> {
    let start = r.position();
    let present = r.bool()?;
    if present {
        block_pos(r)?;
        r.skip(12 + 8 + 1)?;
    }
    let end = r.position();
    if present {
        r.skip(8 + 16)?;
    }
    Ok(if omit { start } else { end })
}

pub fn set_passenger(payload: &[u8]) -> Result<Action> {
    let mut r = Reader::new(payload);
    r.var_i64()?;
    let end = passenger(&mut r, false)?;
    if r.remaining() != 0 {
        return Err(DecodeError::Invalid("trailing passenger data"));
    }
    Ok(Action::Redirect(
        ids::SET_PASSENGER,
        payload[..end].to_vec(),
    ))
}

pub fn add_player(
    payload: &[u8],
    state: &ConnectionState,
    blocks: &BlockRemap,
    omit: bool,
) -> Result<Action> {
    let mut r = Reader::new(payload);
    r.skip(16)?;
    r.string_bytes()?;
    r.var_u64()?;
    r.string_bytes()?;
    r.skip(36)?; // position, motion and rotation
    let mut w = Writer::with_capacity(payload.len());
    w.bytes(&payload[..r.position()]);
    stacks::rewrite(&mut r, &mut w, state, blocks)?;
    let after_item = r.position();
    r.var_i32()?; // game mode
    actor_data(&mut r)?;
    r.skip(10)?; // player ID and two permission levels
    for _ in 0..r.var_u32()? {
        r.skip(22)?; // ability layer, bit masks and speeds
    }
    let passenger = links_and_passenger(&mut r, omit)?;
    w.bytes(&payload[after_item..passenger]);
    let device = r.position();
    r.string_bytes()?;
    r.skip(4)?;
    w.bytes(&payload[device..]);
    Ok(if w.as_slice() == payload {
        Action::Keep
    } else {
        Action::Replace(w.into_vec())
    })
}

pub fn add_actor(payload: &[u8], omit: bool) -> Result<Action> {
    let mut r = Reader::new(payload);
    r.var_i64()?;
    r.var_u64()?;
    r.string_bytes()?;
    r.skip(40)?; // position, motion and four angles
    for _ in 0..r.var_u32()? {
        r.string_bytes()?;
        r.skip(12)?;
    }
    actor_data(&mut r)?;
    let passenger = links_and_passenger(&mut r, omit)?;
    if r.remaining() != 0 {
        return Err(DecodeError::Invalid(
            "unexpected data after actor passenger",
        ));
    }
    Ok(if passenger == payload.len() {
        Action::Keep
    } else {
        Action::Replace(payload[..passenger].to_vec())
    })
}
