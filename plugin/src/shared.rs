use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use bedrock_mv_core::{Action, ClientVersion, ConnectionState, Context, clientbound, ids, serverbound};

/// Result of translating one packet, in terms the event handlers can apply directly.
pub enum Outcome {
    Keep,
    Replace(Vec<u8>),
    Drop,
}

#[derive(Default)]
struct Shared {
    contexts: HashMap<ClientVersion, Arc<Context>>,
    connections: HashMap<u64, ConnectionState>,
}

static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(|| Mutex::new(Shared::default()));

fn lock() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn into_outcome(result: Result<Action, bedrock_mv_core::DecodeError>, packet_id: i32) -> Outcome {
    match result {
        Ok(Action::Keep) => Outcome::Keep,
        Ok(Action::Replace(payload)) => Outcome::Replace(payload),
        Ok(Action::Drop) => Outcome::Drop,
        Err(error) => {
            tracing::warn!("could not translate packet {packet_id}: {error}");
            Outcome::Keep
        }
    }
}

pub fn outgoing(connection: u64, version: ClientVersion, packet_id: i32, payload: &[u8]) -> Outcome {
    let mut shared = lock();
    let ctx = shared
        .contexts
        .entry(version)
        .or_insert_with(|| Arc::new(Context::new(version)))
        .clone();
    // A handshake can end without a PlayerLeave event. Only persist registry
    // removals needed by subsequent creative packets.
    if packet_id == ids::ITEM_REGISTRY {
        shared.connections.remove(&connection);
    }
    let mut fresh = ConnectionState::default();
    let state = shared.connections.get_mut(&connection).unwrap_or(&mut fresh);
    let result = clientbound::translate(&ctx, state, packet_id, payload);
    if !fresh.removed_items.is_empty() {
        shared.connections.insert(connection, fresh);
    }
    into_outcome(result, packet_id)
}

pub fn incoming(version: ClientVersion, packet_id: i32, payload: &[u8]) -> Outcome {
    into_outcome(serverbound::translate(version, packet_id, payload), packet_id)
}

pub fn forget(connection: u64) {
    lock().connections.remove(&connection);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedrock_mv_core::bytes::Writer;

    #[test]
    fn connection_state_only_lives_while_needed_for_creative_content() {
        let version = ClientVersion::V2225;
        let connection = 42;
        outgoing(connection, version, ids::NETWORK_SETTINGS, &[0; 11]);
        assert!(!lock().connections.contains_key(&connection));

        let mut registry = Writer::new();
        registry.var_u32(1);
        registry.string_bytes(b"minecraft:unknown_item");
        registry.u16_le(11);
        registry.bool(false);
        registry.var_i32(2);
        registry.bytes(&[10, 0, 0]);
        outgoing(connection, version, ids::ITEM_REGISTRY, registry.as_slice());
        let creative = [0, 1, 7, 22, 1, 0, 0, 0, 0, 0];
        assert!(matches!(
            outgoing(connection, version, ids::CREATIVE_CONTENT, &creative),
            Outcome::Replace(bytes) if bytes == [0, 0]
        ));
        outgoing(connection, version, ids::ITEM_REGISTRY, &[0]);
        assert!(!lock().connections.contains_key(&connection));

        outgoing(connection, version, ids::ITEM_REGISTRY, registry.as_slice());
        forget(connection);
        assert!(!lock().connections.contains_key(&connection));
    }
}
