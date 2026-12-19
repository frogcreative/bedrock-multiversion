//! Packet ids in the numbering shared by every supported protocol.

pub const RESOURCE_PACK_STACK: i32 = 7;
pub const TEXT: i32 = 9;
pub const ADD_ACTOR: i32 = 13;
pub const UPDATE_BLOCK: i32 = 21;
pub const LEVEL_CHUNK: i32 = 58;
pub const BOSS_EVENT: i32 = 74;
pub const MOVE_ACTOR_DELTA: i32 = 111;
pub const CLIENT_CACHE_STATUS: i32 = 129;
pub const NETWORK_SETTINGS: i32 = 143;
pub const CREATIVE_CONTENT: i32 = 145;
pub const ITEM_REGISTRY: i32 = 162;
pub const PLAY_AUDIO_CONTENT: i32 = 359;

/// Protocol that first defined the packet, for ids that older clients do not know.
pub fn introduced_in(packet_id: i32) -> Option<u32> {
    match packet_id {
        351..=352 => Some(2193),
        353..=360 => Some(2225),
        361..=367 => Some(2259),
        _ => None,
    }
}
