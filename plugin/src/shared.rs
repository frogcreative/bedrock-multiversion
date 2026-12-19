use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use bedrock_mv_core::{Action, ClientVersion, ConnectionState, Context, clientbound, serverbound};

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
    let state = shared.connections.entry(connection).or_default();
    into_outcome(clientbound::translate(&ctx, state, packet_id, payload), packet_id)
}

pub fn incoming(version: ClientVersion, packet_id: i32, payload: &[u8]) -> Outcome {
    into_outcome(serverbound::translate(version, packet_id, payload), packet_id)
}

pub fn forget(connection: u64) {
    lock().connections.remove(&connection);
}
