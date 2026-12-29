use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use bedrock_mv_core::{
    Action, ClientVersion, ConnectionState, Context, DecodeError, clientbound, ids, serverbound,
};

#[derive(Default)]
struct Shared {
    contexts: HashMap<ClientVersion, Arc<Context>>,
    connections: HashMap<u64, Arc<ConnectionState>>,
}

static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(|| Mutex::new(Shared::default()));

fn lock() -> std::sync::MutexGuard<'static, Shared> {
    SHARED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub struct Pending {
    action: Action,
    registry: Option<(u64, ConnectionState)>,
}

impl Pending {
    fn new(result: Result<Action, DecodeError>, packet_id: i32) -> Self {
        let action = result.unwrap_or_else(|error| {
            tracing::warn!("could not translate packet {packet_id}: {error}");
            match packet_id {
                ids::ITEM_REGISTRY
                | ids::CRAFTING_DATA
                | ids::CREATIVE_CONTENT
                | ids::PUMPKIN_PLAY_AUDIO
                | ids::PLAY_AUDIO_CONTENT
                | ids::PUMPKIN_PASSENGER => Action::Drop,
                _ => Action::Keep,
            }
        });
        Self {
            action,
            registry: None,
        }
    }

    // Don't hold the shared lock while the host writes a potentially large event.
    pub fn apply(self, write: impl FnOnce(Action) -> bool) {
        if self.action == Action::Keep || !write(self.action) {
            return;
        }
        if let Some((connection, state)) = self.registry {
            if state.removed_items.is_empty() {
                forget(connection);
            } else {
                lock().connections.insert(connection, Arc::new(state));
            }
        }
    }
}

pub fn outgoing(
    connection: u64,
    version: ClientVersion,
    packet_id: i32,
    payload: &[u8],
) -> Pending {
    let (ctx, state) = {
        let mut shared = lock();
        let ctx = shared
            .contexts
            .entry(version)
            .or_insert_with(|| Arc::new(Context::new(version)))
            .clone();
        (ctx, shared.connections.get(&connection).cloned())
    };
    let mut fresh = ConnectionState::default();
    if packet_id == ids::ITEM_REGISTRY {
        let result = clientbound::translate(&ctx, &mut fresh, packet_id, payload);
        let registry = result.is_ok().then_some((connection, fresh));
        return Pending {
            registry,
            ..Pending::new(result, packet_id)
        };
    }
    Pending::new(
        clientbound::translate_with_registry(
            &ctx,
            state.as_deref().unwrap_or(&fresh),
            packet_id,
            payload,
        ),
        packet_id,
    )
}

pub fn incoming(version: ClientVersion, packet_id: i32, payload: &[u8]) -> Pending {
    Pending::new(
        serverbound::translate(version, packet_id, payload),
        packet_id,
    )
}

pub fn forget(connection: u64) {
    lock().connections.remove(&connection);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedrock_mv_core::bytes::Writer;

    #[test]
    fn registry_changes_only_after_successful_write_and_stays_per_connection() {
        let send = |connection, id, payload: &[u8]| {
            outgoing(connection, ClientVersion::V2225, id, payload)
        };
        send(42, ids::NETWORK_SETTINGS, &[0; 11]).apply(|_| true);
        assert!(!lock().connections.contains_key(&42));
        let mut registry = Writer::new();
        registry.var_u32(1);
        registry.string_bytes(b"minecraft:unknown_item");
        registry.u16_le(11);
        registry.bool(false);
        registry.var_i32(2);
        registry.bytes(&[10, 0, 0]);
        let update = send(42, ids::ITEM_REGISTRY, registry.as_slice());
        assert!(!lock().connections.contains_key(&42));
        update.apply(|_| true);
        assert!(lock().connections[&42].removed_items.contains(&11));
        let creative = [0, 1, 7, 22, 1, 0, 0, 0, 0, 0];
        let view = |id| send(id, ids::CREATIVE_CONTENT, &creative).action;
        assert_eq!(view(42), Action::Replace(vec![0, 0]));
        assert_eq!(view(43), Action::Replace(creative.to_vec()));
        let broken = send(42, ids::ITEM_REGISTRY, &[1]);
        assert_eq!(broken.action, Action::Drop);
        broken.apply(|_| true);
        assert_eq!(view(42), Action::Replace(vec![0, 0]));
        send(42, ids::ITEM_REGISTRY, &[0]).apply(|_| false);
        assert_eq!(view(42), Action::Replace(vec![0, 0]));
        send(42, ids::ITEM_REGISTRY, &[0]).apply(|_| true);
        assert!(!lock().connections.contains_key(&42));
        send(42, ids::ITEM_REGISTRY, registry.as_slice()).apply(|_| true);
        forget(42);
        assert!(!lock().connections.contains_key(&42));
    }
}
