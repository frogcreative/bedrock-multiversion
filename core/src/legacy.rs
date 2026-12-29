//! Bedrock 26.45 (2169) shares the 2168 layout. Protocol 2193 removed
//! presence markers in input and inventory packets, and the player ID in BossEvent.
use crate::bytes::{DecodeError, Reader, Result, Writer};
use crate::{Action, stacks};

pub fn boss_event(payload: &[u8]) -> Result<Action> {
    let mut r = Reader::new(payload);
    r.var_i64()?;
    let mut out = payload.to_vec();
    out.insert(r.position(), 0); // unused player ID for server boss bar updates
    Ok(Action::Replace(out))
}

pub fn stack_response(payload: &[u8]) -> Result<Action> {
    let mut r = Reader::new(payload);
    let mut w = Writer::with_capacity(payload.len());
    let count = r.var_u32()?;
    w.var_u32(count);
    for _ in 0..count {
        w.u8(r.u8()?);
        w.var_i32(r.var_i32()?);
        w.bool(true); // optional containers field
        let present = r.bool()?;
        w.bool(present);
        if !present {
            continue;
        }
        let containers = r.var_u32()?;
        w.var_u32(containers);
        for _ in 0..containers {
            let start = r.position();
            stacks::container_name(&mut r)?;
            w.bytes(&payload[start..r.position()]);
            let slots = r.var_u32()?;
            w.var_u32(slots);
            for _ in 0..slots {
                w.bytes(r.take(3)?);
                w.bool(true); // optional stack network ID field
                let has_id = r.bool()?;
                w.bool(has_id);
                if has_id {
                    w.var_i32(r.var_i32()?);
                }
                w.string_bytes(r.string_bytes()?);
                // Pumpkin writes a string. The older client expects an optional string.
                let filtered = r.string_bytes()?;
                w.bool(!filtered.is_empty());
                if !filtered.is_empty() {
                    w.string_bytes(filtered);
                }
                w.var_i32(r.var_i32()?);
            }
        }
    }
    finish(r, w)
}

fn finish(r: Reader<'_>, w: Writer) -> Result<Action> {
    if r.remaining() != 0 {
        return Err(DecodeError::Invalid("trailing packet data"));
    }
    Ok(Action::Replace(w.into_vec()))
}

// Absence of the field and an explicit None both become a single false tag.
fn optional(r: &mut Reader<'_>, w: &mut Writer) -> Result<bool> {
    let present = r.bool()? && r.bool()?;
    w.bool(present);
    Ok(present)
}

fn legacy_slots(r: &mut Reader<'_>, w: &mut Writer) -> Result<()> {
    w.var_i32(r.var_i32()?);
    let present = r.bool()?;
    w.bool(present);
    if present {
        let count = r.var_u32()?;
        w.var_u32(count);
        for _ in 0..count {
            w.u8(r.u8()?);
            w.string_bytes(r.string_bytes()?);
        }
    }
    Ok(())
}

fn actions(r: &mut Reader<'_>, w: &mut Writer) -> Result<()> {
    let count = r.var_u32()?;
    w.var_u32(count);
    for _ in 0..count {
        w.var_u32(r.var_u32()?);
        if optional(r, w)? {
            w.u8(r.u8()?);
        }
        if optional(r, w)? {
            w.var_u32(r.var_u32()?);
        }
        w.var_u32(r.var_u32()?);
        stacks::copy_stack(r, w)?;
        stacks::copy_stack(r, w)?;
    }
    Ok(())
}

fn use_item(r: &mut Reader<'_>, w: &mut Writer, standalone: bool) -> Result<()> {
    w.var_i32(r.var_i32()?);
    w.u8(r.u8()?); // trigger
    for _ in 0..3 {
        w.var_i32(r.var_i32()?);
    }
    w.u8(r.u8()?); // face
    w.var_i32(r.var_i32()?); // hotbar
    if standalone {
        w.u8(0);
    } // embedded PlayerAuthInput has no hand
    stacks::copy_stack(r, w)?;
    w.bytes(r.take(24)?);
    w.var_u32(r.var_u32()?);
    w.bytes(r.take(2)?);
    Ok(())
}

pub fn transaction(payload: &[u8]) -> Result<Action> {
    let mut r = Reader::new(payload);
    let mut w = Writer::with_capacity(payload.len());
    legacy_slots(&mut r, &mut w)?;
    if !r.bool()? {
        return Err(DecodeError::Invalid("missing transaction type"));
    }
    let kind = r.var_u32()?;
    w.var_u32(kind);
    if !r.bool()? {
        return Err(DecodeError::Invalid("missing transaction actions"));
    }
    actions(&mut r, &mut w)?;
    match kind {
        0 | 1 => {}
        2 => use_item(&mut r, &mut w, true)?,
        3 | 4 => {
            // The remaining layout matches 2193, including the missing hand.
            w.bytes(r.rest());
            return stacks::transaction(w.as_slice());
        }
        _ => return Err(DecodeError::Invalid("unknown transaction type")),
    }
    finish(r, w)
}

pub fn player_input(payload: &[u8]) -> Result<Action> {
    let mut r = Reader::new(payload);
    let mut w = Writer::with_capacity(payload.len());
    w.bytes(r.take(32)?); // rotation, position, motion and head yaw
    let flags = if r.bool()? { r.var_u32()? } else { 0 };
    if flags > 66 {
        return Err(DecodeError::Invalid("too many input flags"));
    }
    // Old flag 65 meant InternalUpdate. Pumpkin now interprets it as SwapOffhand.
    let mut input = [0; 66];
    let mut count = 0;
    for _ in 0..flags {
        match r.var_i32()? {
            65 => continue,
            flag @ 0..=64 => {
                input[count] = flag;
                count += 1;
            }
            _ => return Err(DecodeError::Invalid("unknown player input flag")),
        }
    }
    w.var_u32(count as u32);
    for &flag in &input[..count] {
        w.var_i32(flag);
    }
    w.var_u32(r.var_u32()?); // input mode
    w.var_u32(r.var_u32()?); // play mode
    w.var_i32(r.var_i32()?);
    w.bytes(r.take(8)?);
    w.var_u64(r.var_u64()?);
    w.bytes(r.take(12)?);
    if optional(&mut r, &mut w)? {
        legacy_slots(&mut r, &mut w)?;
        if r.bool()? && r.bool()? {
            actions(&mut r, &mut w)?;
        } else {
            w.var_u32(0);
        }
        use_item(&mut r, &mut w, false)?;
    }
    if optional(&mut r, &mut w)? {
        stack_request(&mut r, &mut w)?;
    }
    if optional(&mut r, &mut w)? {
        let count = r.var_u32()?;
        w.var_u32(count);
        for _ in 0..count {
            for _ in 0..5 {
                w.var_i32(r.var_i32()?);
            } // action, XYZ and face
        }
    }
    if optional(&mut r, &mut w)? {
        w.bytes(r.take(8)?);
    }
    if optional(&mut r, &mut w)? {
        w.var_u64(r.var_u64()?);
    }
    w.bytes(r.take(28)?); // analog input, camera and raw movement
    finish(r, w)
}

pub fn stack_requests(payload: &[u8]) -> Result<Action> {
    let mut r = Reader::new(payload);
    let mut w = Writer::with_capacity(payload.len());
    let count = r.var_u32()?;
    w.var_u32(count);
    for _ in 0..count {
        stack_request(&mut r, &mut w)?;
    }
    if w.as_slice() == payload {
        return Ok(Action::Keep);
    }
    finish(r, w)
}

fn stack_request(r: &mut Reader<'_>, w: &mut Writer) -> Result<()> {
    w.var_i32(r.var_i32()?);
    let count = r.var_u32()?;
    w.var_u32(count);
    for _ in 0..count {
        let kind = r.var_u32()?;
        let legacy = r.u8()?;
        // 2225 inserted CraftDiscPress before the two deprecated actions.
        let mapped = if matches!(kind, 16 | 17) {
            kind + 1
        } else {
            kind
        };
        w.var_u32(mapped);
        w.u8(if u32::from(legacy) == kind {
            mapped as u8
        } else {
            legacy
        });
        let start = r.rest();
        skip_request_action(r, kind)?;
        w.bytes(&start[..start.len() - r.remaining()]);
    }
    let filters = r.var_u32()?;
    w.var_u32(filters);
    for _ in 0..filters {
        w.string_bytes(r.string_bytes()?);
    }
    w.bytes(r.take(4)?);
    Ok(())
}

fn slot(r: &mut Reader<'_>) -> Result<()> {
    stacks::container_name(r)?;
    r.skip(5) // slot and stack ID
}

fn skip_request_action(r: &mut Reader<'_>, kind: u32) -> Result<()> {
    match kind {
        0..=2 => {
            if kind != 2 {
                r.skip(1)?;
            }
            slot(r)?;
            slot(r)?;
        }
        3..=5 => {
            r.skip(1)?;
            slot(r)?;
            if kind == 3 {
                r.skip(1)?;
            }
        }
        6 => r.skip(1)?,
        7 | 16 => {}
        8 | 9 => {
            r.var_i32()?;
            r.var_i32()?;
            if kind == 9 {
                r.skip(4)?;
            }
        }
        10..=13 => {
            r.var_u32()?;
            r.skip(if kind == 13 { 4 } else { 1 })?;
            if kind == 11 {
                for _ in 0..r.var_u32()? {
                    descriptor(r, true)?;
                }
            }
        }
        14 => {
            r.skip(5)?;
            r.var_i32()?;
        }
        15 => {
            r.string_bytes()?;
            r.skip(1)?;
        }
        17 => {
            for _ in 0..r.var_u32()? {
                descriptor(r, false)?;
                r.var_u32()?;
                r.string_bytes()?;
            }
            r.skip(1)?;
        }
        _ => return Err(DecodeError::Invalid("unknown stack request action")),
    }
    Ok(())
}

fn descriptor(r: &mut Reader<'_>, ingredient: bool) -> Result<()> {
    let kind = r.var_u32()?;
    r.skip(1)?;
    match kind {
        0 => {}
        1 => {
            r.string_bytes()?;
            r.var_i32()?;
        }
        2 if ingredient => {
            r.string_bytes()?;
            r.skip(2)?;
        }
        3 if ingredient => {
            r.string_bytes()?;
        }
        _ => return Err(DecodeError::Invalid("unknown recipe descriptor")),
    }
    r.skip(2)
}
