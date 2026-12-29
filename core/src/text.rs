use crate::bytes::{Reader, Result};

/// Protocol 2259 added a queue flag after the parameters of category 2 messages.
/// The prefix is identical in both directions, up to the start of the flag.
pub(crate) fn queue_flag_offset(payload: &[u8]) -> Result<Option<usize>> {
    let mut r = Reader::new(payload);
    r.bool()?;
    let category = r.u8()?;
    if category != 2 {
        return Ok(None);
    }
    r.u8()?;
    r.string_bytes()?;
    let params = r.var_u32()?;
    for _ in 0..params {
        r.string_bytes()?;
    }
    Ok(Some(r.position()))
}
