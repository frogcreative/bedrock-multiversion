# bedrock-multiversion

Pumpkin plugin that lets Bedrock clients older than the server join, using the version data from
GeyserMC. Pumpkin speaks protocol 2259 (1.26.70); the plugin admits older protocols and rewrites
packets in both directions.

| Client | Protocol | Status |
|---|---|---|
| 26.60 – 26.66 | 2225 | enabled by default |
| 26.50 – 26.52 | 2193 | `experimental-older-versions`, incomplete |
| 26.45 | 2169 | `experimental-older-versions`, incomplete |
| 26.40 – 26.44 | 2168 | `experimental-older-versions`, incomplete |

## What is translated for 2225

Clientbound: Text, NetworkSettings, ResourcePackStack, LevelChunk (block palette remap), UpdateBlock
(remap), ItemRegistry and CreativeContent (items the client lacks are removed, missing group icons cleared,
block ids remapped), and packets newer than the client are dropped.
Serverbound: ClientCacheStatus (caching is switched off so chunks arrive inline), Text.

Block ids the old version lacks are replaced with the closest block of the same family, or stone.
The tables come from Geyser's palettes for each version.

## Not done yet

Older clients need more than the 2225 set. Missing, in order of importance:
StartGame (the editor migration byte 2225 added), AddPlayer, PlayerList, ItemStackResponse,
InventoryTransaction and PlayerAuthInput (2193), BossEvent (2193), and block ids inside inventory and crafting packets.
CraftingData and inventory packets are passed through unchanged for every version, so recipes or
items the old client lacks can still break it. Nothing here has been run against a real client.

## Build

CI builds it: push to GitHub and download the `bedrock-multiversion` artifact. Locally:

    rustup target add wasm32-wasip3
    cargo test --workspace
    cargo build --release --target wasm32-wasip3 -p bedrock-multiversion

Put `target/wasm32-wasip3/release/bedrock_multiversion.wasm` in Pumpkin's `plugins/` folder.

The plugin depends on `pumpkin-plugin-api` from Pumpkin's git `master`. Pin `rev = "..."` in
`plugin/Cargo.toml` to the commit your server was built from if the API has moved.

## Regenerating the tables

    python3 tools/gen_mappings.py <Geyser>/core/src/main/resources/bedrock core/data

## Cost

The plugin listens to every play-phase packet event. Pumpkin decodes each packet into its typed form
before calling plugins, so this adds host-side work for every player, not just old clients.
