use crate::Action;
use crate::bytes::{DecodeError, Reader, Result};

fn hand_offset(payload: &[u8]) -> Result<usize> {
    let mut r = Reader::new(payload);
    r.u8()?;
    r.var_u64()?;
    r.skip(4)?;
    if r.bool()? {
        r.string_bytes()?;
    }
    Ok(r.position())
}

pub fn to_client(payload: &[u8]) -> Result<Action> {
    let end = hand_offset(payload)?;
    if payload.len() != end + 1 {
        return Err(DecodeError::Invalid("expected animation hand"));
    }
    Ok(Action::Replace(payload[..end].to_vec()))
}

pub fn to_server(payload: &[u8]) -> Result<Action> {
    if hand_offset(payload)? != payload.len() {
        return Err(DecodeError::Invalid("unexpected data after swing source"));
    }
    let mut out = payload.to_vec();
    out.push(0); // main hand
    Ok(Action::Replace(out))
}
