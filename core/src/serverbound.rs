use crate::bytes::{Result, Writer};
use crate::version::ClientVersion;
use crate::{Action, ids};

/// Translates a packet from an older client to Pumpkin.
pub fn translate(version: ClientVersion, packet_id: i32, payload: &[u8]) -> Result<Action> {
    match packet_id {
        // Blob caching moves chunk palettes out of reach, so ask Pumpkin to send them inline.
        ids::CLIENT_CACHE_STATUS => Ok(disable_cache(payload)),
        ids::ANIMATE if version.predates(2225) => crate::animate::to_server(payload),
        ids::SELECT_RECIPE if version == ClientVersion::V2225 => {
            let mut r = crate::bytes::Reader::new(payload);
            r.u8()?;
            r.var_i32()?;
            if r.remaining() != 0 {
                return Err(crate::DecodeError::Invalid("trailing stonecutter data"));
            }
            Ok(Action::Redirect(
                ids::PUMPKIN_SELECT_RECIPE,
                payload.to_vec(),
            ))
        }
        ids::PLAYER_AUTH_INPUT => crate::legacy::player_input(version, payload),
        ids::ITEM_STACK_REQUEST if version.predates(2225) => crate::legacy::stack_requests(payload),
        ids::INVENTORY_TRANSACTION if version.predates(2193) => crate::legacy::transaction(payload),
        ids::INVENTORY_TRANSACTION if version == ClientVersion::V2193 => {
            crate::stacks::transaction(payload)
        }
        ids::TEXT if version.predates(2259) => insert_text_queue_flag(payload),
        _ => Ok(Action::Keep),
    }
}

fn disable_cache(payload: &[u8]) -> Action {
    if payload.first().is_some_and(|enabled| *enabled != 0) {
        Action::Replace(vec![0])
    } else {
        Action::Keep
    }
}

fn insert_text_queue_flag(payload: &[u8]) -> Result<Action> {
    let Some(insert_at) = crate::text::queue_flag_offset(payload)? else {
        return Ok(Action::Keep);
    };
    let mut w = Writer::with_capacity(payload.len() + 1);
    w.bytes(&payload[..insert_at]);
    w.bool(false);
    w.bytes(&payload[insert_at..]);
    Ok(Action::Replace(w.into_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_support_is_switched_off() {
        assert_eq!(
            translate(ClientVersion::V2225, ids::CLIENT_CACHE_STATUS, &[1]).unwrap(),
            Action::Replace(vec![0])
        );
        assert_eq!(
            translate(ClientVersion::V2225, ids::CLIENT_CACHE_STATUS, &[0]).unwrap(),
            Action::Keep
        );
    }

    #[test]
    fn chat_text_is_untouched() {
        let mut w = Writer::new();
        w.bool(false);
        w.u8(1);
        w.u8(1);
        w.string_bytes(b"name");
        w.string_bytes(b"hello");
        w.string_bytes(b"xuid");
        w.string_bytes(b"");
        w.bool(false);
        assert_eq!(
            translate(ClientVersion::V2225, ids::TEXT, w.as_slice()).unwrap(),
            Action::Keep
        );
    }

    #[test]
    fn parameterised_text_gains_the_queue_flag() {
        let mut head = Writer::new();
        head.bool(true);
        head.u8(2);
        head.u8(2);
        head.string_bytes(b"msg");
        head.var_u32(1);
        head.string_bytes(b"p");
        let mut tail = Writer::new();
        tail.string_bytes(b"xuid");
        tail.string_bytes(b"");
        tail.bool(false);

        let mut input = Writer::new();
        input.bytes(head.as_slice());
        input.bytes(tail.as_slice());
        let mut expected = Writer::new();
        expected.bytes(head.as_slice());
        expected.bool(false);
        expected.bytes(tail.as_slice());
        assert_eq!(
            translate(ClientVersion::V2225, ids::TEXT, input.as_slice()).unwrap(),
            Action::Replace(expected.into_vec())
        );
    }
}
