//! Bedrock 26.45 wire fixtures. Protocol 2169 uses the 2168 packet layouts.
use bedrock_mv_core::{
    Action, ClientVersion, ConnectionState, Context, clientbound, ids, serverbound,
};

const OLD: ClientVersion = ClientVersion::V2169;
const NEW: ClientVersion = ClientVersion::V2193;

fn outgoing(version: ClientVersion, id: i32, payload: &[u8]) -> Action {
    clientbound::translate(
        &Context::new(version),
        &mut ConnectionState::default(),
        id,
        payload,
    )
    .unwrap()
}

fn input_prefix(flags: &[u8]) -> Vec<u8> {
    let mut data = vec![42; 32];
    data.extend(flags);
    data.extend([1, 0, 1]); // input mode, play mode, signed interaction model
    data.extend([8; 8]);
    data.extend([200, 1]); // tick
    data.extend([4; 12]);
    data
}

#[test]
fn movement_converts_optional_fields_and_does_not_swap_hands() {
    for (flags, expected_flags) in [
        (&[1, 3, 12, 128, 1, 130, 1][..], &[2, 12, 128, 1][..]),
        (&[0], &[0]),
    ] {
        let mut old = input_prefix(flags);
        old.extend([1, 0, 0, 1, 0, 1, 0, 1, 0]);
        old.extend([9; 28]);
        let mut expected = input_prefix(expected_flags);
        expected.extend([0; 5]);
        expected.extend([9; 28]);
        assert_eq!(
            serverbound::translate(OLD, ids::PLAYER_AUTH_INPUT, &old),
            Ok(Action::Replace(expected.clone()))
        );
        assert_eq!(
            serverbound::translate(NEW, ids::PLAYER_AUTH_INPUT, &expected),
            Ok(Action::Keep)
        );
    }
}

fn use_item(main_hand: bool) -> Vec<u8> {
    let mut buf = vec![0, 1, 236, 4, 128, 1, 203, 6, 3, 0];
    if main_hand {
        buf.push(0);
    }
    buf.extend([0; 8]); // item
    buf.extend([5; 24]); // player and click positions
    buf.extend([253, 89, 1, 0]);
    buf
}

#[test]
fn input_with_interaction_stack_request_block_actions_and_vehicle() {
    let mut old = input_prefix(&[1, 4, 68, 70, 72, 90]);
    let mut current = input_prefix(&[4, 68, 70, 72, 90]);
    old.extend([1, 1, 0, 0, 1, 1, 0]);
    current.extend([1, 0, 0, 0]);
    old.extend(use_item(false));
    current.extend(use_item(false));
    let mut request = vec![1, 1, 0, 0, 2]; // one take action
    request.extend([1, 1, 40, 0, 0, 0, 3, 1, 0, 0, 0]); // dynamic container
    request.extend([2, 0, 3, 2, 0, 0, 0]); // regular container
    request.extend([1, 1, b'x', 255, 255, 255, 255]); // filter and cause
    for field in [
        request,
        vec![1, 2, 0, 128, 1, 2, 4],
        vec![6; 8],
        vec![172, 2],
    ] {
        old.extend([1, 1]);
        old.extend(&field);
        current.push(1);
        current.extend(&field);
    }
    old.extend([7; 28]);
    current.extend([7; 28]);
    assert_eq!(
        serverbound::translate(OLD, ids::PLAYER_AUTH_INPUT, &old),
        Ok(Action::Replace(current))
    );
    for end in 0..old.len() {
        assert!(serverbound::translate(OLD, ids::PLAYER_AUTH_INPUT, &old[..end]).is_err());
    }
}

#[test]
fn transactions_convert_sources_and_add_main_hand() {
    let mut old = vec![3, 1, 1, 0, 1, 4, 1, 2, 1, 1, 0, 1, 1, 7, 1, 0, 2];
    let mut current = vec![3, 1, 1, 0, 1, 4, 2, 1, 0, 1, 7, 0, 2];
    old.extend([0; 16]);
    current.extend([0; 16]);
    old.extend(use_item(false));
    current.extend(use_item(true));
    assert_eq!(
        serverbound::translate(OLD, ids::INVENTORY_TRANSACTION, &old),
        Ok(Action::Replace(current))
    );
    for kind in [3, 4] {
        let mut old = vec![0, 0, 1, kind, 1, 0];
        let mut current = vec![0, 0, kind, 0];
        let mut data = if kind == 3 {
            vec![200, 1, 2, 4]
        } else {
            vec![0, 2]
        };
        let offset = data.len();
        data.extend([0; 8]);
        data.extend(vec![5; if kind == 3 { 24 } else { 12 }]);
        old.extend(&data);
        data.insert(if kind == 3 { offset } else { data.len() }, 0);
        current.extend(data);
        assert_eq!(
            serverbound::translate(OLD, ids::INVENTORY_TRANSACTION, &old),
            Ok(Action::Replace(current))
        );
    }
}

#[test]
fn craft_actions_shift_past_the_new_disc_press_action() {
    let old = [1, 1, 3, 12, 12, 5, 1, 16, 16, 17, 17, 0, 1, 0, 0, 0, 0, 0];
    let mut current = old;
    current[7..11].copy_from_slice(&[17, 17, 18, 18]);
    assert_eq!(
        serverbound::translate(OLD, ids::ITEM_STACK_REQUEST, &old),
        Ok(Action::Replace(current.to_vec()))
    );
}

#[test]
fn stack_responses_include_outer_presence_markers() {
    let current = [
        2, 1, 3, 0, // failed request
        0, 1, 1, 1, 4, 0, 2, // success with one container and two slots
        3, 3, 1, 1, 128, 1, 1, b'a', 1, b'b', 0, 4, 4, 0, 0, 0, 0, 2,
    ];
    let old = [
        2, 1, 3, 1, 0, 0, 1, 1, 1, 1, 4, 0, 2, 3, 3, 1, 1, 1, 128, 1, 1, b'a', 1, 1, b'b', 0, 4, 4,
        0, 1, 0, 0, 0, 2,
    ];
    assert_eq!(
        outgoing(OLD, ids::ITEM_STACK_RESPONSE, &current),
        Action::Replace(old.to_vec())
    );
    assert_eq!(
        outgoing(NEW, ids::ITEM_STACK_RESPONSE, &current),
        Action::Keep
    );
}

#[test]
fn boss_bar_ids_and_packet_cutoff_follow_2169() {
    let packet = [200, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0];
    let mut old = packet.to_vec();
    old.insert(2, 0);
    assert_eq!(
        outgoing(OLD, ids::BOSS_EVENT, &packet),
        Action::Replace(old)
    );
    assert_eq!(outgoing(NEW, ids::BOSS_EVENT, &packet), Action::Keep);
    assert_eq!(outgoing(OLD, 352, &[]), Action::Drop);
    assert_eq!(outgoing(NEW, 352, &[]), Action::Keep);
    assert!(
        !Context::new(OLD)
            .items
            .knows("minecraft:black_concrete_slab")
    );
    assert!(
        Context::new(NEW)
            .items
            .knows("minecraft:black_concrete_slab")
    );
}
