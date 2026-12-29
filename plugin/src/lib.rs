mod shared;

use bedrock_mv_core::ClientVersion;
use pumpkin_plugin_api::{
    Context, EventPriority, Plugin, PluginMetadata, Result, Server, register_plugin,
    events::{
        BedrockConnectionPacketReceivedEvent, BedrockConnectionPacketSentEvent, EventHandler,
        EventRef, PacketReceivedEvent, PacketSentEvent, PlayerLeaveEvent,
    },
};
use shared::Outcome;

const ENABLED: &[ClientVersion] = &ClientVersion::ALL;

struct MultiVersion;

struct ConnectionSent;
struct ConnectionReceived;
struct PlaySent;
struct PlayReceived;
struct Leave;

fn enabled_version(protocol: u32) -> Option<ClientVersion> {
    ENABLED.iter().copied().find(|v| v.protocol() == protocol)
}

impl EventHandler<BedrockConnectionPacketSentEvent> for ConnectionSent {
    async fn handle(&self, _server: Server, event: EventRef<'_, BedrockConnectionPacketSentEvent>) {
        let Ok(mut data) = event.get() else { return };
        let Some(version) = enabled_version(data.protocol_version) else { return };
        match shared::outgoing(data.connection_id, version, data.packet_id, &data.raw_payload) {
            Outcome::Keep => {}
            Outcome::Replace(payload) => {
                data.raw_payload = payload;
                let _ = event.set(data);
            }
            Outcome::Drop => {
                data.cancelled = true;
                let _ = event.set(data);
            }
        }
    }
}

impl EventHandler<BedrockConnectionPacketReceivedEvent> for ConnectionReceived {
    async fn handle(
        &self,
        _server: Server,
        event: EventRef<'_, BedrockConnectionPacketReceivedEvent>,
    ) {
        let Ok(mut data) = event.get() else { return };
        let Some(version) = enabled_version(data.protocol_version) else { return };
        match shared::incoming(version, data.packet_id, &data.raw_payload) {
            Outcome::Keep => {}
            Outcome::Replace(payload) => {
                data.raw_payload = payload;
                let _ = event.set(data);
            }
            Outcome::Drop => {
                data.cancelled = true;
                let _ = event.set(data);
            }
        }
    }
}

impl EventHandler<PacketSentEvent> for PlaySent {
    async fn handle(&self, _server: Server, event: EventRef<'_, PacketSentEvent>) {
        let Ok(mut data) = event.get() else { return };
        let Some(bedrock) = data.player.as_bedrock() else { return };
        let Some(version) = enabled_version(bedrock.get_protocol_version()) else { return };
        let connection = bedrock.get_connection_id();
        match shared::outgoing(connection, version, data.packet_id, &data.raw_payload) {
            Outcome::Keep => {}
            Outcome::Replace(payload) => {
                data.raw_payload = payload;
                let _ = event.set(data);
            }
            Outcome::Drop => {
                data.cancelled = true;
                let _ = event.set(data);
            }
        }
    }
}

impl EventHandler<PacketReceivedEvent> for PlayReceived {
    async fn handle(&self, _server: Server, event: EventRef<'_, PacketReceivedEvent>) {
        let Ok(mut data) = event.get() else { return };
        let Some(bedrock) = data.player.as_bedrock() else { return };
        let Some(version) = enabled_version(bedrock.get_protocol_version()) else { return };
        match shared::incoming(version, data.packet_id, &data.raw_payload) {
            Outcome::Keep => {}
            Outcome::Replace(payload) => {
                data.raw_payload = payload;
                let _ = event.set(data);
            }
            Outcome::Drop => {
                data.cancelled = true;
                let _ = event.set(data);
            }
        }
    }
}

impl EventHandler<PlayerLeaveEvent> for Leave {
    async fn handle(&self, _server: Server, event: EventRef<'_, PlayerLeaveEvent>) {
        let Ok(data) = event.get() else { return };
        if let Some(bedrock) = data.player.as_bedrock() {
            shared::forget(bedrock.get_connection_id());
        }
    }
}

impl Plugin for MultiVersion {
    fn new() -> Self {
        Self
    }

    fn metadata(&self) -> PluginMetadata {
        PluginMetadata {
            name: "bedrock-multiversion".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            authors: Vec::new(),
            description: "Lets older Bedrock clients join, using Geyser's version data".into(),
            dependencies: Vec::new(),
            permissions: Vec::new(),
        }
    }

    async fn on_load(&self, context: Context) -> Result<()> {
        let protocols: Vec<u32> = ENABLED.iter().map(|version| version.protocol()).collect();
        context.register_bedrock_versions(&protocols);

        context.register_event_handler::<BedrockConnectionPacketSentEvent, _>(
            ConnectionSent,
            EventPriority::Normal,
            true,
        );
        context.register_event_handler::<BedrockConnectionPacketReceivedEvent, _>(
            ConnectionReceived,
            EventPriority::Normal,
            true,
        );
        context.register_event_handler::<PacketSentEvent, _>(PlaySent, EventPriority::Normal, true);
        context.register_event_handler::<PacketReceivedEvent, _>(
            PlayReceived,
            EventPriority::Normal,
            true,
        );
        context.register_event_handler::<PlayerLeaveEvent, _>(Leave, EventPriority::Lowest, false);

        tracing::info!("admitting Bedrock protocols {protocols:?}");
        Ok(())
    }
}

register_plugin!(MultiVersion);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_build_admits_all_supported_protocols() {
        assert_eq!(enabled_version(2168), Some(ClientVersion::V2168));
        assert_eq!(enabled_version(2169), Some(ClientVersion::V2169));
        assert_eq!(enabled_version(2193), Some(ClientVersion::V2193));
        assert_eq!(enabled_version(2225), Some(ClientVersion::V2225));
        assert_eq!(enabled_version(2259), None);
        assert_eq!(enabled_version(2167), None);
    }
}
