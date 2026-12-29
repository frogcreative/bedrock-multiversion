use bedrock_mv_core::ClientVersion;

const OLD: ClientVersion = ClientVersion::V2168;

mod legacy;

#[test]
fn chunk_uses_26_40_palette_and_omits_biome_update_flag() {
    use bedrock_mv_core::{Action, ConnectionState, Context, bytes::Writer, clientbound, ids};

    // This network ID is absent from the 26.40 palette but already known to 26.50.
    let source = -49_975_147;
    let target = 46_432_752;
    assert_eq!(
        Context::new(ClientVersion::V2193).blocks.map(source),
        source
    );

    fn chunk(block: i32, biome_flag: bool) -> Vec<u8> {
        let mut data = Writer::new();
        data.bytes(&[9, 1, 0, 1]); // one storage, single block palette
        data.var_i32(block);
        data.bytes(&[1, 0, 0]); // biome and border data
        let mut packet = Writer::new();
        packet.bytes(&[0, 0, 0, 1, 0, 0, 0]); // one inline sub-chunk
        packet.string_bytes(data.as_slice());
        if biome_flag {
            packet.bool(false);
        }
        packet.into_vec()
    }

    assert_eq!(
        clientbound::translate(
            &Context::new(OLD),
            &mut ConnectionState::default(),
            ids::LEVEL_CHUNK,
            &chunk(source, true),
        ),
        Ok(Action::Replace(chunk(target, false)))
    );
}
