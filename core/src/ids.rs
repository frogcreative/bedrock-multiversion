//! Bedrock packet IDs and provisional IDs used by the pinned Pumpkin host.

pub const RESOURCE_PACK_STACK: i32 = 7;
pub const TEXT: i32 = 9;
pub const START_GAME: i32 = 11;
pub const ADD_PLAYER: i32 = 12;
pub const ADD_ACTOR: i32 = 13;
pub const ADD_ITEM_ACTOR: i32 = 15;
pub const UPDATE_BLOCK: i32 = 21;
pub const INVENTORY_TRANSACTION: i32 = 30;
pub const MOB_EQUIPMENT: i32 = 31;
pub const MOB_ARMOR_EQUIPMENT: i32 = 32;
pub const ANIMATE: i32 = 44;
pub const INVENTORY_CONTENT: i32 = 49;
pub const INVENTORY_SLOT: i32 = 50;
pub const CRAFTING_DATA: i32 = 52;
pub const LEVEL_CHUNK: i32 = 58;
pub const PLAYER_LIST: i32 = 63;
pub const BOSS_EVENT: i32 = 74;
pub const TRANSFER: i32 = 85;
pub const SET_SCORE: i32 = 108;
pub const MOVE_ACTOR_DELTA: i32 = 111;
pub const CLIENT_CACHE_STATUS: i32 = 129;
pub const NETWORK_SETTINGS: i32 = 143;
pub const PLAYER_AUTH_INPUT: i32 = 144;
pub const CREATIVE_CONTENT: i32 = 145;
pub const ITEM_STACK_REQUEST: i32 = 147;
pub const ITEM_STACK_RESPONSE: i32 = 148;
pub const ITEM_REGISTRY: i32 = 162;
// The pinned Pumpkin revision still uses provisional IDs for these packets.
pub const PUMPKIN_PLAY_AUDIO: i32 = 331;
pub const PUMPKIN_SELECT_RECIPE: i32 = 332;
pub const PUMPKIN_SYNC_RECIPE: i32 = 333;
pub const PUMPKIN_PASSENGER: i32 = 335;
pub const SELECT_RECIPE: i32 = 354;
pub const SYNC_RECIPE: i32 = 355;
pub const SET_PASSENGER: i32 = 357;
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
