# bedrock-multiversion

Pumpkin plugin that lets Bedrock clients older than the server join, using the version data from
GeyserMC. Pumpkin speaks protocol 2259 (1.26.70). The plugin admits older protocols and rewrites
packets in both directions.

| Client | Protocol | Status |
|---|---|---|
| 26.60 – 26.66 | 2225 | enabled by default |
| 26.50 – 26.52 | 2193 | enabled by default |
| 26.45 | 2169 | enabled by default |
| 26.40 – 26.44 | 2168 | enabled by default |

## Translation for all default protocols

The plugin translates text, transfers, network settings and resource pack flags. It disables
client blob caching so it can remap chunk palettes and block updates. StartGame omits server
block definitions missing from the client palette.

ItemRegistry, CreativeContent and CraftingData use the client's item list. Unsupported recipes
are filtered while surviving recipe IDs stay unchanged. Inventory, equipment, held items and
dropped items use the client's block IDs. Removed items appear as empty stacks on the client.
The server keeps the original inventory.

Block IDs the old version lacks are replaced with the closest block of the same family, or stone.
The tables come from [GeyserMC/Geyser](https://github.com/GeyserMC/Geyser), which also
inspired the plugin's translation approach. See [third-party credits](THIRD_PARTY.md).

## Bedrock 26.60–26.66 (protocol 2225)

The plugin maps Pumpkin's provisional stonecutter, audio and block passenger packet IDs.
It removes newer passenger and playback fields. Both 2225 and 2193 use a hand byte in
embedded item interactions that Pumpkin's current PlayerAuthInput reader omits.

## Bedrock 26.50–26.52 (protocol 2193)

Install the standard WASM build for all three patch versions. They share the 26.50 block and
item tables. The plugin also handles these differences from protocol 2225.

- StartGame and LevelChunk omit the editor migration byte and the biome update flag.
- PlayerList stores the PlayFab ID inside each skin. AddPlayer and AddActor omit block passenger data.
- Animate is translated in both directions. Entity interactions and item releases from older clients
  use the main hand when Pumpkin requires a hand field.
- Standalone and embedded stack requests translate the two deprecated crafting actions that
  shifted when 2225 introduced the disc press.

## Bedrock 26.40–26.45 (protocols 2168 and 2169)

Bedrock 26.40–26.44 uses protocol 2168. Bedrock 26.45 uses 2169.
Named score removals use Geyser's hotfix layout for 2168 and the base layout for 2169.
Both use the 26.40 Geyser block and item tables. They also get the translations above, plus
conversions for movement input, inventory transactions, stack requests and responses, actor
movement ticks and boss bars.

## Limitations

Packet tests cover 2168, 2169, 2193 and 2225. Live Bedrock sessions have yet to be verified.
Pumpkin cannot distinguish the hand in embedded item interactions. Check offhand use and
stonecutter selection on a test server before deploying. Clients sharing protocol 2168
cannot be distinguished by protocol number alone.

See the [changelog](CHANGELOG.md) for the changes in version 0.2.0.

## Build

Download the `bedrock-multiversion` artifact from GitHub Actions or build it locally.

    rustup target add wasm32-wasip3
    cargo test --locked --workspace --all-features
    cargo build --locked --release --target wasm32-wasip3 -p bedrock-multiversion

Put `target/wasm32-wasip3/release/bedrock_multiversion.wasm` in Pumpkin's `plugins/` folder.
One WASM file covers every version listed above. Remove any previous experimental copy when
upgrading. The Cargo feature `experimental-older-versions` is accepted for compatibility and
has no effect.

The plugin API is pinned to [Pumpkin cfe64448](https://github.com/Pumpkin-MC/Pumpkin/commit/cfe644483a030140832c6e6812d5942319f71b3d).
Recheck packet IDs and serializers before changing the revision.

## Regenerating the tables

Use [Geyser d34130ba](https://github.com/GeyserMC/Geyser/tree/d34130ba123c4a6e9a3b7bde2c8180faf1b56f7e) to reproduce the bundled data.

    python3 tools/gen_mappings.py <Geyser>/core/src/main/resources/bedrock core/data

## Cost

The plugin listens to every play-phase packet event. Pumpkin decodes each packet into its typed form
before calling plugins, so this adds host-side work for every player, not just old clients.
