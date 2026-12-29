# Changelog

## 0.2.0 — Compatibility and stability

This release targets Pumpkin protocol 2259 at [cfe64448](https://github.com/Pumpkin-MC/Pumpkin/commit/cfe644483a030140832c6e6812d5942319f71b3d).
The supported client range remains 26.40–26.45, 26.50–26.52 and 26.60–26.66.

### Packet translation

- Filter crafting recipes with unsupported named ingredients or removed outputs. Preserve recipe network IDs, remap output blocks and update list counts.
- Apply inventory, equipment, dropped item and held item filtering to 2225 as well. Unknown items appear empty on the client. The server inventory stays intact.
- Filter data-driven block definitions missing from the target palette in StartGame.
- Translate embedded item use for 2193 and 2225. Shift deprecated crafting actions for 2193 in standalone and embedded stack requests.
- Encode named score removals using the 2168 hotfix layout. Keep the base format on 2169.
- Translate Pumpkin's provisional stonecutter, audio and block passenger packet IDs for 2225. Strip unsupported passenger and playback options.

### Reliability and builds

- Apply per-connection registry changes only after a successful event write. Log event access failures and keep the previous registry on failure.
- Translate packets outside the shared state lock and avoid rebuilding ordinary movement packets on 2193 and 2225.
- Pin the Pumpkin plugin API and commit Cargo.lock. CI checks formatting, Clippy and tests, then packages the WASM with documentation and license notices.

### Validation

Packet tests and the static Pumpkin registry, creative inventory and recipe fixtures cover all four older protocols. Live multiplayer sessions, offhand behavior and stonecutter selection still need verification with Bedrock clients.
