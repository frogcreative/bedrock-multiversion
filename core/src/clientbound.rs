use std::collections::HashSet;

use crate::bytes::{DecodeError, Reader, Result, Writer};
use crate::version::ClientVersion;
use crate::{Action, blocks::BlockRemap, chunk, ids, items};

/// Tables for one client version, built once and shared by every connection on that version.
pub struct Context {
    pub version: ClientVersion,
    pub blocks: BlockRemap,
    pub items: items::ItemSet,
}

impl Context {
    pub fn new(version: ClientVersion) -> Self {
        Self {
            version,
            blocks: BlockRemap::embedded(version),
            items: items::ItemSet::embedded(version),
        }
    }
}

/// What later packets need to know about earlier ones on the same connection.
#[derive(Default)]
pub struct ConnectionState {
    pub removed_items: HashSet<i32>,
}

/// Translates a packet from Pumpkin to an older client.
pub fn translate(
    ctx: &Context,
    state: &mut ConnectionState,
    packet_id: i32,
    payload: &[u8],
) -> Result<Action> {
    if packet_id == ids::ITEM_REGISTRY {
        let (out, removed) = items::filter_item_registry(payload, &ctx.items)?;
        state.removed_items = removed;
        return Ok(Action::Replace(out));
    }
    translate_with_registry(ctx, state, packet_id, payload)
}

/// Translate a non-registry packet using a snapshot of the last applied registry.
pub fn translate_with_registry(
    ctx: &Context,
    state: &ConnectionState,
    packet_id: i32,
    payload: &[u8],
) -> Result<Action> {
    let version = ctx.version;

    if ids::introduced_in(packet_id).is_some_and(|protocol| version.predates(protocol)) {
        return Ok(Action::Drop);
    }

    match packet_id {
        ids::TEXT if version.predates(2259) => strip_text_queue_flag(payload),
        ids::SET_SCORE if version == ClientVersion::V2168 => crate::legacy::set_score(payload),
        ids::PUMPKIN_PLAY_AUDIO | ids::PUMPKIN_SYNC_RECIPE | ids::PUMPKIN_PASSENGER
            if version.predates(2225) =>
        {
            Ok(Action::Drop)
        }
        ids::PUMPKIN_SYNC_RECIPE => Ok(Action::Redirect(ids::SYNC_RECIPE, payload.to_vec())),
        ids::PUMPKIN_PASSENGER => crate::players::set_passenger(payload),
        ids::PLAY_AUDIO_CONTENT | ids::PUMPKIN_PLAY_AUDIO if payload.is_empty() => Ok(Action::Drop),
        ids::PLAY_AUDIO_CONTENT | ids::PUMPKIN_PLAY_AUDIO => {
            audio(payload, packet_id == ids::PUMPKIN_PLAY_AUDIO)
        }
        ids::NETWORK_SETTINGS => Ok(strip_sctp_profile(payload)),
        ids::RESOURCE_PACK_STACK => Ok(editor_pack_flag(payload)),
        ids::LEVEL_CHUNK => {
            chunk::translate_level_chunk(payload, version.predates(2225), &ctx.blocks)
        }
        ids::UPDATE_BLOCK => remap_update_block(payload, &ctx.blocks),
        ids::START_GAME => crate::players::start_game(payload, version),
        ids::ADD_PLAYER => {
            crate::players::add_player(payload, state, &ctx.blocks, version.predates(2225))
        }
        ids::ADD_ACTOR => crate::players::add_actor(payload, version.predates(2225)),
        ids::PLAYER_LIST if version.predates(2225) => crate::players::player_list(payload),
        ids::ANIMATE if version.predates(2225) => crate::animate::to_client(payload),
        ids::INVENTORY_CONTENT
        | ids::INVENTORY_SLOT
        | ids::MOB_EQUIPMENT
        | ids::MOB_ARMOR_EQUIPMENT
        | ids::ADD_ITEM_ACTOR => crate::stacks::inventory(packet_id, payload, state, &ctx.blocks),
        ids::TRANSFER => strip_transfer_ui(payload),
        ids::BOSS_EVENT if version.predates(2193) => crate::legacy::boss_event(payload),
        ids::ITEM_STACK_RESPONSE if version.predates(2193) => {
            crate::legacy::stack_response(payload)
        }
        ids::MOVE_ACTOR_DELTA if version.predates(2193) => strip_move_tick(payload),
        ids::ITEM_REGISTRY => Err(DecodeError::Invalid("registry requires mutable state")),
        ids::CRAFTING_DATA => crate::recipes::translate(ctx, state, payload),
        ids::CREATIVE_CONTENT => {
            let out = items::filter_creative_content(payload, &state.removed_items, &ctx.blocks)?;
            Ok(Action::Replace(out))
        }
        _ => Ok(Action::Keep),
    }
}

fn audio(payload: &[u8], pumpkin: bool) -> Result<Action> {
    let mut r = Reader::new(payload);
    for _ in 0..4 {
        r.string_bytes()?;
    }
    for _ in 0..3 {
        r.var_i32()?;
    }
    r.skip(8)?; // volume and pitch
    let mut out = Writer::with_capacity(payload.len());
    out.bytes(&payload[..r.position()]);
    if pumpkin {
        out.var_i32(0); // Pumpkin omits the loop count
    } else {
        out.var_i32(r.var_i32()?);
    }
    let start = r.position();
    r.bool()?;
    if r.bool()? {
        r.skip(8)?;
    }
    if r.bool()? {
        r.skip(4)?;
    }
    out.bytes(&payload[start..r.position()]);
    if r.bool()? {
        r.skip(4)?;
    } // delay and attachment arrived in 2259
    if r.bool()? {
        r.var_u64()?;
    }
    if r.remaining() != 0 {
        return Err(DecodeError::Invalid("trailing audio data"));
    }
    Ok(Action::Redirect(ids::PLAY_AUDIO_CONTENT, out.into_vec()))
}

fn strip_text_queue_flag(payload: &[u8]) -> Result<Action> {
    let Some(offset) = crate::text::queue_flag_offset(payload)? else {
        return Ok(Action::Keep);
    };
    let (_, tail) = payload[offset..].split_first().ok_or(DecodeError::Eof)?;
    let mut w = Writer::with_capacity(payload.len() - 1);
    w.bytes(&payload[..offset]);
    w.bytes(tail);
    Ok(Action::Replace(w.into_vec()))
}

/// The SCTP recovery profile byte was appended in 2259.
fn strip_sctp_profile(payload: &[u8]) -> Action {
    if payload.len() == 11 {
        Action::Replace(payload[..10].to_vec())
    } else {
        Action::Keep
    }
}

/// 2259 turned the editor-packs flag into a bit set; older clients read a plain bool.
fn editor_pack_flag(payload: &[u8]) -> Action {
    match payload.last() {
        Some(&last) if last > 1 => {
            let mut out = payload.to_vec();
            let end = out.len() - 1;
            out[end] = 1;
            Action::Replace(out)
        }
        _ => Action::Keep,
    }
}

fn remap_update_block(payload: &[u8], blocks: &BlockRemap) -> Result<Action> {
    let mut r = Reader::new(payload);
    r.var_i32()?;
    r.var_u32()?;
    r.var_i32()?;
    let id_start = r.position();
    let id = r.var_u32()? as i32;
    let mapped = blocks.map(id);
    if mapped == id {
        return Ok(Action::Keep);
    }
    let mut w = Writer::with_capacity(payload.len());
    w.bytes(&payload[..id_start]);
    w.var_u32(mapped as u32);
    w.bytes(r.rest());
    Ok(Action::Replace(w.into_vec()))
}

/// Pumpkin writes two absent options after the reload flag. Only the first
/// (gathering information) exists on clients older than 2259.
fn strip_transfer_ui(payload: &[u8]) -> Result<Action> {
    let mut r = Reader::new(payload);
    r.string_bytes()?;
    r.skip(3)?; // port and reload flag
    if r.rest() == [0, 0] {
        Ok(Action::Replace(payload[..payload.len() - 1].to_vec()))
    } else {
        Ok(Action::Keep)
    }
}

/// 2193 appended the server tick to MoveActorDelta.
fn strip_move_tick(payload: &[u8]) -> Result<Action> {
    let mut r = Reader::new(payload);
    r.var_u64()?;
    for _ in 0..3 {
        if r.bool()? {
            r.skip(4)?;
        }
    }
    for _ in 0..3 {
        if r.bool()? {
            r.skip(1)?;
        }
    }
    r.skip(4)?;
    let end = r.position();
    r.var_u64()?;
    if r.remaining() != 0 {
        return Err(DecodeError::Invalid("unexpected data after move tick"));
    }
    Ok(Action::Replace(payload[..end].to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(version: ClientVersion) -> Context {
        Context {
            version,
            blocks: BlockRemap::from_pairs(&[5, 0, 0, 0, 6, 0, 0, 0]),
            items: items::ItemSet::from_lines("minecraft:apple\n"),
        }
    }

    fn run(version: ClientVersion, id: i32, payload: &[u8]) -> Action {
        let mut state = ConnectionState::default();
        translate(&context(version), &mut state, id, payload).unwrap()
    }

    #[test]
    fn parameterised_text_loses_only_the_queue_flag() {
        // Translation with one parameter, XUID, platform id and filtered message.
        let old = [1, 2, 2, 1, b'm', 1, 1, b'p', 1, b'x', 1, b'y', 1, 1, b'f'];
        for queue in [0, 1] {
            let mut current = old.to_vec();
            current.insert(8, queue);
            for version in ClientVersion::ALL {
                assert_eq!(
                    run(version, ids::TEXT, &current),
                    Action::Replace(old.to_vec())
                );
            }
        }
        let chat = [0, 1, 1, 1, b'n', 1, b'm', 0, 0, 0];
        assert_eq!(run(ClientVersion::V2225, ids::TEXT, &chat), Action::Keep);
    }

    #[test]
    fn network_settings_loses_the_sctp_byte() {
        let payload = [0u8; 11];
        assert_eq!(
            run(ClientVersion::V2225, ids::NETWORK_SETTINGS, &payload),
            Action::Replace(vec![0; 10])
        );
    }

    #[test]
    fn editor_pack_bit_set_collapses_to_bool() {
        assert_eq!(
            run(ClientVersion::V2225, ids::RESOURCE_PACK_STACK, &[9, 9, 2]),
            Action::Replace(vec![9, 9, 1])
        );
        assert_eq!(
            run(ClientVersion::V2225, ids::RESOURCE_PACK_STACK, &[9, 0]),
            Action::Keep
        );
    }

    #[test]
    fn packets_newer_than_the_client_are_dropped() {
        assert_eq!(run(ClientVersion::V2225, 361, &[]), Action::Drop);
        assert_eq!(run(ClientVersion::V2225, 355, &[]), Action::Keep);
        assert_eq!(run(ClientVersion::V2193, 355, &[]), Action::Drop);
        assert_eq!(
            run(ClientVersion::V2225, ids::PLAY_AUDIO_CONTENT, &[]),
            Action::Drop
        );
    }

    #[test]
    fn update_block_is_remapped() {
        let mut w = Writer::new();
        w.var_i32(1);
        w.var_u32(64);
        w.var_i32(-1);
        w.var_u32(5);
        w.var_u32(3);
        w.var_u32(0);
        let mut expected = Writer::new();
        expected.var_i32(1);
        expected.var_u32(64);
        expected.var_i32(-1);
        expected.var_u32(6);
        expected.var_u32(3);
        expected.var_u32(0);
        assert_eq!(
            run(ClientVersion::V2225, ids::UPDATE_BLOCK, w.as_slice()),
            Action::Replace(expected.into_vec())
        );
    }

    #[test]
    fn add_actor_optional_is_stripped_before_2225() {
        let mut actor = vec![1, 2, 0]; // unique ID, runtime ID, empty type
        actor.extend([0; 40 + 5]); // vectors, attributes, metadata, properties, links
        let mut current = actor.clone();
        current.push(0);
        assert_eq!(
            run(ClientVersion::V2193, ids::ADD_ACTOR, &current),
            Action::Replace(actor)
        );
        assert_eq!(
            run(ClientVersion::V2225, ids::ADD_ACTOR, &current),
            Action::Keep
        );
    }

    #[test]
    fn move_delta_tick_is_stripped_before_2193() {
        let mut w = Writer::new();
        w.var_u64(42);
        w.bool(true);
        w.bytes(&1.5f32.to_le_bytes());
        w.bool(false);
        w.bool(false);
        w.bool(false);
        w.bool(true);
        w.u8(200);
        w.bool(false);
        w.bytes(&[1, 0, 0, 0]);
        let body = w.as_slice().to_vec();
        let mut with_tick = Writer::new();
        with_tick.bytes(&body);
        with_tick.var_u64(300);
        assert_eq!(
            run(
                ClientVersion::V2168,
                ids::MOVE_ACTOR_DELTA,
                with_tick.as_slice()
            ),
            Action::Replace(body)
        );
    }

    #[test]
    fn registry_then_creative_content_stay_consistent() {
        let mut registry = Writer::new();
        registry.var_u32(2);
        for (name, id) in [("minecraft:apple", 1i16), ("minecraft:new_thing", 2)] {
            registry.string_bytes(name.as_bytes());
            registry.bytes(&id.to_le_bytes());
            registry.bool(false);
            registry.var_i32(2);
            registry.bytes(&[10, 0, 0]);
        }
        let ctx = context(ClientVersion::V2225);
        let mut state = ConnectionState::default();
        translate(&ctx, &mut state, ids::ITEM_REGISTRY, registry.as_slice()).unwrap();
        assert!(state.removed_items.contains(&2));
        assert!(!state.removed_items.contains(&1));
    }
}
