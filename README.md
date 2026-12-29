# bedrock-multiversion

Pumpkin plugin that lets Bedrock clients older than the server join, using the version data from
GeyserMC. Pumpkin speaks protocol 2259 (1.26.70); the plugin admits older protocols and rewrites
packets in both directions.

| Client | Protocol | Status |
|---|---|---|
| 26.60 – 26.66 | 2225 | enabled by default |
| 26.50 – 26.52 | 2193 | enabled by default |
| 26.45 | 2169 | `experimental-older-versions`, incomplete |
| 26.40 – 26.44 | 2168 | `experimental-older-versions`, incomplete |

## Translation for both default protocols

Clientbound: Text, Transfer, NetworkSettings, ResourcePackStack, LevelChunk (block palette remap), UpdateBlock
(remap), ItemRegistry and CreativeContent (items the client lacks are removed, missing group icons cleared,
block ids remapped), and packets newer than the client are dropped.
Serverbound: ClientCacheStatus (caching is switched off so chunks arrive inline), Text.

Block ids the old version lacks are replaced with the closest block of the same family, or stone.
The tables come from Geyser's palettes for each version.

## Bedrock 26.50–26.52 (protocol 2193)

Install the standard WASM build for all three patch versions. They share the 26.50 block and
item tables. The plugin also handles these differences from protocol 2225.

- StartGame and LevelChunk omit the editor migration byte and the biome update flag.
- PlayerList stores the PlayFab ID inside each skin. AddPlayer and AddActor omit block passenger data.
- Animate is translated in both directions. Entity interactions and item releases from older clients
  use the main hand when Pumpkin requires a hand field.
- Inventory, equipment, held items and dropped items use the client's block IDs. Items removed from
  the registry appear as empty stacks on the client. Server inventory data stays unchanged.

## Limitations

CraftingData passes through unchanged, so recipes with unsupported items can still cause problems.
Protocol 2225 uses the original inventory packets. The experimental 26.40–26.45 versions still need
additional translation for inventory transactions, stack responses, player input and boss events.
Packet tests cover protocol 2193, but a live session with a Bedrock client has yet to be verified.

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
