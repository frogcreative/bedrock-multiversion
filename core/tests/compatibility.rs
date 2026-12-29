use bedrock_mv_core::{
    Action, BlockRemap,
    ClientVersion::{self, *},
    ConnectionState, Context, ItemSet,
    bytes::Writer,
    clientbound,
    ids::*,
    serverbound,
};

fn outgoing(version: ClientVersion, id: i32, payload: &[u8]) -> Action {
    let ctx = Context {
        version,
        blocks: BlockRemap::default(),
        items: ItemSet::default(),
    };
    clientbound::translate(&ctx, &mut ConnectionState::default(), id, payload).unwrap()
}

fn craft_packet(filtered: bool, clean: bool) -> Vec<u8> {
    let mut w = Writer::new();
    for shaped in [true, false] {
        w.var_u32(if filtered { 1 } else { 3 });
        // Invalid result, unknown named ingredient, then a valid tag-based recipe.
        for n in (if filtered { 2 } else { 0 })..3 {
            w.string_bytes(b"custom:recipe");
            if shaped {
                w.bytes(&[2, 2]);
            }
            w.bytes(&[1, 1]);
            w.string_bytes(if n == 2 { b"item_tag" } else { b"name" });
            w.string_bytes(if n == 1 {
                b"minecraft:missing"
            } else {
                b"minecraft:planks"
            });
            w.bytes(&[0, 2]);
            w.var_u32(2);
            for id in [1, if n == 0 { -7 } else { 2 }] {
                w.var_i32(id);
                w.u16_le(4);
                w.var_u32(0);
                w.var_i32(if filtered { 200 } else { 5 });
                w.string_bytes(b"opaque");
            }
            w.bytes(&[9; 16]);
            w.string_bytes(b"stonecutter");
            w.var_i32(1);
            if shaped {
                w.bool(true);
            }
            w.bytes(&[1, 2, 0]);
            w.var_u32(2300 + n);
        }
    }
    w.var_u32(1);
    w.bytes(&[5; 16]);
    w.var_u32(3200);
    w.bytes(&[0; 3]); // user and chemistry
    w.var_u32(if filtered { 0 } else { 1 });
    if !filtered {
        w.string_bytes(b"smithing");
        w.bytes(&[0; 9]); // three empty ingredients
        w.var_i32(-7);
        w.bytes(&[1, 0, 0, 0, 0]);
        w.string_bytes(b"smithing_table");
        w.var_u32(4000);
    }
    w.var_u32(0); // trim
    w.var_u32(if filtered { 1 } else { 2 });
    if !filtered {
        w.bytes(&[2, 0, 13, 0, 4, 0]);
    }
    w.bytes(&[2, 13, 2, 0, 4, 0]); // metadata -7 is not an ID
    w.var_u32(if filtered { 0 } else { 1 });
    if !filtered {
        w.bytes(&[2, 4, 13]);
    }
    w.var_u32(0);
    w.bool(clean);
    w.into_vec()
}

#[test]
fn recipes_filter_ingredients_and_outputs_and_preserve_network_ids() {
    let ctx = Context {
        version: V2225,
        blocks: BlockRemap::from_pairs(&[5, 0, 0, 0, 200, 0, 0, 0]),
        items: ItemSet::from_lines("minecraft:planks"),
    };
    let mut state = ConnectionState::default();
    state.removed_items.insert(-7);
    for clean in [true, false] {
        let current = craft_packet(false, clean);
        let expected = craft_packet(true, clean);
        let tx =
            |data: &[u8]| clientbound::translate_with_registry(&ctx, &state, CRAFTING_DATA, data);
        assert_eq!(tx(&current), Ok(Action::Replace(expected.clone())));
        assert_eq!(tx(&expected), Ok(Action::Keep));
        for len in 0..current.len() {
            assert!(tx(&current[..len]).is_err());
        }
    }
}

fn movement(flags: &[u8]) -> Vec<u8> {
    let mut p = vec![0; 32];
    p.extend(flags);
    p.extend([1, 0, 0]);
    p.extend([0; 21]);
    p
}

#[test]
fn modern_interactions_align_the_item_with_pumpkins_descriptor() {
    for version in [V2193, V2225] {
        let mut ordinary = movement(&[1, 130, 1]);
        ordinary.extend([0; 33]);
        assert_eq!(
            serverbound::translate(version, PLAYER_AUTH_INPUT, &ordinary),
            Ok(Action::Keep)
        );
        let mut host = movement(&[1, 68]);
        host.extend([1, 0, 0, 0]); // interaction, legacy request, slots and actions
        host.extend([0, 1, 0, 0, 0, 1, 0]);
        let hand = host.len();
        host.extend([1, 0, 1, 0, 0, 0, 0, 10]); // stone ID 1, count 1
        host.extend([0; 10 + 24 + 3 + 4 + 28]);
        let tx = |data: &[u8]| serverbound::translate(version, PLAYER_AUTH_INPUT, data);
        assert_eq!(tx(&host), Ok(Action::Keep));
        for slot in [0, 1] {
            let mut client = host.clone();
            client.insert(hand, slot);
            assert_eq!(tx(&client), Ok(Action::Replace(host.clone())));
            assert!(tx(&client[..hand]).is_err());
        }
    }
}

#[test]
fn stack_request_action_shift_stops_at_disc_press() {
    let old = [1, 2, 16, 16, 17, 17, 0, 1, 0, 255, 255, 255, 255];
    let mut new = old;
    new[2..6].copy_from_slice(&[17, 17, 18, 18]);
    let embedded = |req: &[u8]| {
        let mut packet = movement(&[1, 72]);
        packet.extend([0, 1]);
        packet.extend(req);
        packet.extend([0; 31]);
        packet
    };
    let standalone = |req: &[u8]| [&[1][..], req].concat();
    for (id, client, server) in [
        (ITEM_STACK_REQUEST, standalone(&old), standalone(&new)),
        (PLAYER_AUTH_INPUT, embedded(&old), embedded(&new)),
    ] {
        assert_eq!(
            serverbound::translate(V2193, id, &client),
            Ok(Action::Replace(server.clone()))
        );
        assert_eq!(serverbound::translate(V2225, id, &server), Ok(Action::Keep));
    }
    let disc = embedded(&[1, 1, 16, 16, 1, b'x', 1, 0, 0, 0, 0, 0]);
    assert_eq!(
        serverbound::translate(V2225, PLAYER_AUTH_INPUT, &disc),
        Ok(Action::Keep)
    );
}

#[test]
fn hotfix_score_markers_are_specific_to_2168_named_removals() {
    let packet = |extra: bool| {
        let mut w = Writer::new();
        w.var_u32(4);
        for (index, kind) in [0, 3, 0, 0].into_iter().enumerate() {
            let unnamed = index == 0;
            w.var_u32(kind);
            w.string_bytes(if kind == 0 {
                b"remove"
            } else {
                b"changefakeplayer"
            });
            w.var_u64(3333);
            if kind == 0 {
                w.bool(!unnamed);
                if unnamed {
                    continue;
                }
                if extra {
                    w.bool(true);
                }
            }
            w.string_bytes(b"kills");
            if kind == 3 {
                w.bytes(&[0; 4]);
                w.string_bytes(b"Alex");
            }
        }
        w.into_vec()
    };
    assert_eq!(
        outgoing(V2168, SET_SCORE, &packet(false)),
        Action::Replace(packet(true))
    );
    for version in [V2169, V2193, V2225] {
        assert_eq!(outgoing(version, SET_SCORE, &packet(false)), Action::Keep);
    }
}

#[test]
fn stonecutter_ids_are_directional() {
    assert_eq!(
        serverbound::translate(V2225, 354, &[12, 10]),
        Ok(Action::Redirect(332, vec![12, 10]))
    );
    assert_eq!(
        serverbound::translate(V2225, 332, &[12, 10]),
        Ok(Action::Keep)
    );
    assert_eq!(
        outgoing(V2225, 333, &[4, 12, 10]),
        Action::Redirect(355, vec![4, 12, 10])
    );
    for id in [331, 333, 335] {
        assert_eq!(outgoing(V2193, id, &[1]), Action::Drop);
    }
}

#[test]
fn pumpkin_audio_inserts_loop_count_and_strips_new_playback_options() {
    let mut host = vec![0, 0, 0, 1, b'x', 0, 0, 0];
    host.extend([0; 8]);
    let mut expected = host.clone();
    expected.push(0);
    let extras = [1, 1, 1, 2, 3, 4, 5, 6, 7, 8, 1, 9, 10, 11, 12];
    host.extend(extras);
    expected.extend(extras);
    host.extend([1, 0, 1, 2, 3, 1, 128, 1]);
    assert_eq!(outgoing(V2225, 331, &host), Action::Redirect(359, expected));
}

#[test]
fn passenger_pose_survives_without_2259_block_type_and_pack() {
    let mut data = vec![4, 1, 2, 4, 6];
    data.extend([1; 21]);
    let mut current = data.clone();
    current.extend([2; 24]);
    assert_eq!(outgoing(V2225, 335, &current), Action::Redirect(357, data));
    assert_eq!(
        outgoing(V2225, 335, &[4, 0]),
        Action::Redirect(357, vec![4, 0])
    );
}

#[test]
fn start_game_filters_only_unknown_vanilla_definitions() {
    fn start(editor: bool, names: &[&str]) -> Vec<u8> {
        let mut w = Writer::new();
        w.bytes(&[0; 3 + 20 + 10 + 1 + 5 + 3 + 4]);
        if editor {
            w.u8(2);
        }
        w.bytes(&[0; 1 + 3 + 11 + 4 + 1]);
        w.bytes(&[1, 0, 0, 0, 1, b'x', 1]); // one experiment
        w.bytes(&[0; 18 + 1 + 9 + 2 + 5 + 3 + 12]);
        w.var_u32(names.len() as u32);
        for name in names {
            w.string_bytes(name.as_bytes());
            w.bytes(&[10, 0, 3, 1, b'k', 2, 0]);
        }
        w.bytes(&[4, 5, 6]);
        w.into_vec()
    }
    let names = [
        "custom:block",
        "minecraft:black_concrete_slab",
        "minecraft:calcite_pillar",
    ];
    let current = start(true, &names);
    for version in ClientVersion::ALL {
        let n = if version.predates(2193) { 1 } else { 2 };
        assert_eq!(
            outgoing(version, START_GAME, &current),
            Action::Replace(start(version == V2225, &names[..n]))
        );
    }
}
