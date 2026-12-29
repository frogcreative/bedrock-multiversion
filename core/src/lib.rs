//! Packet translation between the protocol Pumpkin speaks and older Bedrock client protocols.

mod animate;
pub mod blocks;
pub mod bytes;
pub mod chunk;
pub mod clientbound;
pub mod ids;
pub mod items;
mod legacy;
pub mod nbt;
mod players;
mod recipes;
pub mod serverbound;
mod stacks;
mod text;
pub mod version;

pub use blocks::BlockRemap;
pub use bytes::DecodeError;
pub use clientbound::{ConnectionState, Context};
pub use items::ItemSet;
pub use version::ClientVersion;

/// What the plugin should do with a packet after translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Keep,
    Replace(Vec<u8>),
    Redirect(i32, Vec<u8>),
    Drop,
}
