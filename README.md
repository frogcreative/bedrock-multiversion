# bedrock-multiversion

Pumpkin plugin that lets Bedrock clients older than the server join, using the version data from
GeyserMC. Pumpkin speaks protocol 2259 (1.26.70); the plugin admits older protocols and rewrites
packets in both directions.

| Client | Protocol | Status |
|---|---|---|
| 26.60 – 26.66 | 2225 | enabled by default |
| 26.50 – 26.52 | 2193 | enabled by default |
| 26.45 | 2169 | enabled by default |
| 26.40 – 26.44 | 2168 | enabled by default |

## Translation for all default protocols

Clientbound: Text, Transfer, NetworkSettings, ResourcePackStack, LevelChunk (block palette remap), UpdateBlock
(remap), ItemRegistry and CreativeContent (items the client lacks are removed, missing group icons cleared,
block ids remapped), and packets newer than the client are dropped.
Serverbound: ClientCacheStatus (caching is switched off so chunks arrive inline), Text.

Block ids the old version lacks are replaced with the closest block of the same family, or stone.
The tables come from [GeyserMC/Geyser](https://github.com/GeyserMC/Geyser), which also
inspired the plugin's translation approach. See [third-party credits](THIRD_PARTY.md).

## Bedrock 26.50–26.52 (protocol 2193)

Install the standard WASM build for all three patch versions. They share the 26.50 block and
item tables. The plugin also handles these differences from protocol 2225.

- StartGame and LevelChunk omit the editor migration byte and the biome update flag.
- PlayerList stores the PlayFab ID inside each skin. AddPlayer and AddActor omit block passenger data.
- Animate is translated in both directions. Entity interactions and item releases from older clients
  use the main hand when Pumpkin requires a hand field.
- Inventory, equipment, held items and dropped items use the client's block IDs. Items removed from
  the registry appear as empty stacks on the client. Server inventory data stays unchanged.

## Bedrock 26.40–26.45 (protocols 2168 and 2169)

Bedrock 26.40–26.44 uses protocol 2168. Bedrock 26.45 uses 2169 with the same packet layouts.
Both use the 26.40 Geyser block and item tables. They also get the translations above, plus
conversions for movement input, inventory transactions, stack requests and responses, actor
movement ticks and boss bars.

## Limitations

CraftingData passes through unchanged, so recipes with unsupported items can still cause problems.
Protocol 2225 uses the original inventory packets. Packet tests cover 2168, 2169 and 2193.
Live sessions with Bedrock clients have yet to be verified.

## Build

CI builds it: push to GitHub and download the `bedrock-multiversion` artifact. Locally:

    rustup target add wasm32-wasip3
    cargo test --workspace
    cargo build --release --target wasm32-wasip3 -p bedrock-multiversion

Put `target/wasm32-wasip3/release/bedrock_multiversion.wasm` in Pumpkin's `plugins/` folder.
One WASM file covers every version listed above. Remove any previous experimental copy when
upgrading. The Cargo feature `experimental-older-versions` is accepted for compatibility and
has no effect.

The plugin depends on `pumpkin-plugin-api` from Pumpkin's git `master`. Pin `rev = "..."` in
`plugin/Cargo.toml` to the commit your server was built from if the API has moved.

## Regenerating the tables

    python3 tools/gen_mappings.py <Geyser>/core/src/main/resources/bedrock core/data

## Cost

The plugin listens to every play-phase packet event. Pumpkin decodes each packet into its typed form
before calling plugins, so this adds host-side work for every player, not just old clients.
