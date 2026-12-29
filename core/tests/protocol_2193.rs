//! Wire-level checks for Bedrock 26.50–26.52 against Pumpkin protocol 2259.
use bedrock_mv_core::{
    Action, BlockRemap, ClientVersion, ConnectionState, Context, DecodeError, ItemSet,
    bytes::Writer, clientbound, ids, serverbound,
};

const OLD: ClientVersion = ClientVersion::V2193;
const NEW: ClientVersion = ClientVersion::V2225;

fn outgoing(version: ClientVersion, id: i32, payload: &[u8]) -> Result<Action, DecodeError> {
    let ctx = Context {
        version,
        blocks: BlockRemap::from_pairs(&[5, 0, 0, 0, 200, 0, 0, 0]),
        items: ItemSet::default(),
    };
    let mut state = ConnectionState::default();
    state.removed_items.insert(-7);
    clientbound::translate(&ctx, &mut state, id, payload)
}

fn check(id: i32, current: &[u8], old: &[u8]) {
    assert_eq!(
        outgoing(OLD, id, current),
        Ok(Action::Replace(old.to_vec()))
    );
    assert_eq!(outgoing(NEW, id, current), Ok(Action::Keep));
}

#[test]
fn start_game_preserves_variable_width_fields_and_world_data() {
    let mut w = Writer::new();
    w.var_u64(9999);
    w.var_u64(333);
    w.var_i32(1);
    w.bytes(&[7; 20]);
    w.bytes(&[8; 10]);
    w.string_bytes(b"custom");
    w.bytes(&[0, 2, 2, 0, 4]);
    for pos in [-900, 64, 180] {
        w.var_i32(pos);
    }
    w.bytes(&[1, 0, 1, 0]);
    let offset = w.len();
    w.var_i32(-1);
    w.bytes(&[0; 3 + 11 + 4 + 1]); // education, weather, multiplayer, rules
    w.bytes(&[0; 4 + 18]); // experiments, permissions and locks
    w.string_bytes(b"1.26.70");
    w.bytes(&[0; 9 + 2 + 5 + 3 + 12]); // world settings to enchantment seed
    w.var_u32(0);
    w.bytes(&[4, 5, 6]);
    let mut current = w.as_slice().to_vec();
    current.insert(offset, 2);
    check(ids::START_GAME, &current, w.as_slice());
    assert!(outgoing(OLD, ids::START_GAME, &current[..offset + 1]).is_err());
}

fn player_list(current: bool) -> Vec<u8> {
    let mut w = Writer::new();
    w.var_u32(3);
    for n in 1..=2 {
        w.bytes(&[1, 0]);
        w.bytes(&[n; 16]);
        w.var_u64(200);
        w.string_bytes(b"Steve");
        w.string_bytes(b"xuid");
        let fab = [n; 130];
        if current {
            w.string_bytes(&fab);
        }
        w.string_bytes(b"chat");
        w.bytes(&[8, 0, 0, 0]);
        w.string_bytes(b"skin");
        if !current {
            w.string_bytes(&fab);
        }
        w.string_bytes(b"patch");
        w.bytes(&[0; 8]);
        w.string_bytes(&[1; 260]);
        w.u8(1); // animation
        w.bytes(&[0; 8]);
        w.string_bytes(b"data");
        w.bytes(&[1, 0, 0, 0, 0, 1]);
        w.bytes(&[0; 8 + 6 + 5]); // empty cape, strings, arm and color
        w.u8(1);
        w.string_bytes(b"hat");
        w.bytes(&[0; 21]);
        w.string_bytes(b"product");
        w.u8(1);
        w.string_bytes(b"hair");
        w.bytes(&[4; 16]);
        w.bytes(&[0; 5]);
        w.string_bytes(b"true");
        w.string_bytes(b"hash");
        w.bytes(&[0; 7]);
    }
    w.bytes(&[0, 1]); // removal
    w.bytes(&[9; 16]);
    w.into_vec()
}

#[test]
fn playfab_id_moves_into_each_skin_and_removals_are_preserved() {
    let current = player_list(true);
    check(ids::PLAYER_LIST, &current, &player_list(false));
    for len in 0..current.len() {
        assert!(outgoing(OLD, ids::PLAYER_LIST, &current[..len]).is_err());
    }
    let mut removal = vec![1, 0, 1];
    removal.extend([0; 16]);
    assert_eq!(outgoing(OLD, ids::PLAYER_LIST, &removal), Ok(Action::Keep));
}

fn stack(block: u32) -> Vec<u8> {
    let mut w = Writer::new();
    w.u16_le(23);
    w.u16_le(2);
    w.var_u32(500);
    w.bool(true);
    w.var_i32(-400);
    w.var_u32(block);
    w.string_bytes(b"opaque");
    w.into_vec()
}

#[test]
fn add_player_preserves_metadata_links_device_and_platform() {
    let mut prefix = vec![7; 16];
    prefix.extend([1, b'p', 8, 0]);
    prefix.extend([0; 36]);
    let mut fields = vec![2, 2, 4, 4, 4, 1, b'p', 0, 7, 7, 128, 1]; // game mode, two metadata entries
    fields.extend([1, 0, 2, 0]); // one integer property
    fields.extend([0; 10]);
    fields.push(1);
    fields.extend([0; 22]);
    fields.extend([1, 4, 6, 1, 0, 0, 0, 0, 0, 0]); // one link
    let device = [2, b'p', b'c', 8, 0, 0, 0];
    let expected = [&prefix[..], &stack(200), &fields, &device].concat();
    let mut passenger = vec![1, 128, 1, 0, 2];
    passenger.extend([1; 45]);
    for optional in [vec![0], passenger] {
        let current = [&prefix[..], &stack(5), &fields, &optional, &device].concat();
        assert_eq!(
            outgoing(OLD, ids::ADD_PLAYER, &current),
            Ok(Action::Replace(expected.clone()))
        );
        let keep = if optional[0] == 0 {
            1
        } else {
            optional.len() - 24
        };
        let modern = [
            &prefix[..],
            &stack(200),
            &fields,
            &optional[..keep],
            &device,
        ]
        .concat();
        assert_eq!(
            outgoing(NEW, ids::ADD_PLAYER, &current),
            Ok(Action::Replace(modern))
        );
        assert!(outgoing(OLD, ids::ADD_PLAYER, &current[..current.len() - 1]).is_err());
    }
}

fn check_stack(id: i32, current: &[u8], expected: &[u8]) {
    for version in ClientVersion::ALL {
        assert_eq!(
            outgoing(version, id, current),
            Ok(Action::Replace(expected.to_vec()))
        );
    }
}

#[test]
fn inventory_preserves_slots_stack_ids_and_dynamic_containers() {
    let container = [3, 1, 9, 0, 0, 0];
    let removed = [249, 255, 1, 0, 0, 0, 5, 0];
    check_stack(
        ids::INVENTORY_CONTENT,
        &[&[4, 2][..], &stack(5), &removed, &container, &stack(5)].concat(),
        &[&[4, 2][..], &stack(200), &[0; 8], &container, &stack(200)].concat(),
    );
    check_stack(
        ids::INVENTORY_SLOT,
        &[&[4, 7, 1][..], &container, &[1], &removed, &stack(5)].concat(),
        &[&[4, 7, 1][..], &container, &[1], &[0; 8], &stack(200)].concat(),
    );
    let unchanged = [&[0, 0, 0, 0][..], &stack(12)].concat();
    assert_eq!(
        outgoing(OLD, ids::INVENTORY_SLOT, &unchanged),
        Ok(Action::Keep)
    );
}

#[test]
fn equipment_and_dropped_item_keep_their_packet_suffixes() {
    for (id, prefix, tail) in [
        (ids::MOB_EQUIPMENT, vec![3], vec![1, 2, 0]),
        (ids::MOB_ARMOR_EQUIPMENT, vec![3], vec![0; 32]),
        (ids::ADD_ITEM_ACTOR, vec![4, 3], vec![0; 26]),
    ] {
        check_stack(
            id,
            &[&prefix[..], &stack(5), &tail].concat(),
            &[&prefix[..], &stack(200), &tail].concat(),
        );
    }
}

#[test]
fn animations_translate_both_directions() {
    for old in [
        &b"\x01\x2a\0\0\0\0\x01\x06attack"[..],
        &[0, 1, 0, 0, 0, 0, 0],
    ] {
        let mut current = old.to_vec();
        current.push(0);
        check(ids::ANIMATE, &current, old);
        assert_eq!(
            serverbound::translate(OLD, ids::ANIMATE, old),
            Ok(Action::Replace(current.clone()))
        );
        assert_eq!(
            serverbound::translate(NEW, ids::ANIMATE, &current),
            Ok(Action::Keep)
        );
    }
}

#[test]
fn inventory_transactions_insert_hand_only_where_missing() {
    for kind in [3, 4] {
        let mut old = vec![3, 1, 1, 2, 2, 5, 6, kind, 1]; // legacy slots, one action
        old.extend([0, 1, 2, 0, 4]);
        old.extend(stack(2));
        old.extend([0; 8]);
        if kind == 3 {
            old.extend([128, 1]);
        }
        old.extend([2, 6]);
        let item = old.len();
        old.extend(stack(3));
        old.extend(vec![42; if kind == 3 { 24 } else { 12 }]);
        let mut current = old.clone();
        current.insert(if kind == 3 { item } else { old.len() }, 0);
        assert_eq!(
            serverbound::translate(OLD, ids::INVENTORY_TRANSACTION, &old),
            Ok(Action::Replace(current.clone()))
        );
        assert_eq!(
            serverbound::translate(NEW, ids::INVENTORY_TRANSACTION, &current),
            Ok(Action::Keep)
        );
        assert!(serverbound::translate(OLD, ids::INVENTORY_TRANSACTION, &old[..item]).is_err());
    }
    assert_eq!(
        serverbound::translate(OLD, ids::INVENTORY_TRANSACTION, &[0, 0, 2, 0]),
        Ok(Action::Keep)
    );
}

#[test]
fn transfer_retains_the_gathering_option() {
    assert_eq!(
        outgoing(OLD, ids::TRANSFER, &[1, b'x', 191, 74, 1, 0, 0]),
        Ok(Action::Replace(vec![1, b'x', 191, 74, 1, 0]))
    );
}

#[test]
fn registry_and_inventory_use_the_26_50_item_table() {
    let mut registry = Writer::new();
    registry.var_u32(1);
    registry.string_bytes(b"minecraft:disc_press");
    registry.u16_le(23);
    registry.bytes(&[0, 4, 10, 0, 0]);
    let mut state = ConnectionState::default();
    let ctx = Context::new(OLD);
    assert!(Context::new(NEW).items.knows("minecraft:disc_press"));
    assert_eq!(
        clientbound::translate(&ctx, &mut state, ids::ITEM_REGISTRY, registry.as_slice()),
        Ok(Action::Replace(vec![0]))
    );
    let slot = [&[0, 4, 0, 0][..], &stack(0)].concat();
    assert_eq!(
        clientbound::translate(&ctx, &mut state, ids::INVENTORY_SLOT, &slot),
        Ok(Action::Replace([&[0, 4, 0, 0][..], &[0; 8]].concat()))
    );
}
