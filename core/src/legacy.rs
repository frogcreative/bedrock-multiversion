//! Protocols 2168 and 2169 share the legacy input layout. Protocol 2193 removed
//! presence markers in input and inventory packets, and the player ID in BossEvent.
use crate::bytes::{DecodeError, Reader, Result, Writer};
use crate::{Action, ClientVersion, stacks};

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
fn optional(r: &mut Reader<'_>, w: &mut Writer, double: bool) -> Result<bool> {
    let present = r.bool()? && (!double || r.bool()?);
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

fn actions(r: &mut Reader<'_>, w: &mut Writer, double: bool) -> Result<()> {
    let count = r.var_u32()?;
    w.var_u32(count);
    for _ in 0..count {
        w.var_u32(r.var_u32()?);
        if optional(r, w, double)? {
            w.u8(r.u8()?);
        }
        if optional(r, w, double)? {
            w.var_u32(r.var_u32()?);
        }
        w.var_u32(r.var_u32()?);
        stacks::copy_stack(r, w)?;
        stacks::copy_stack(r, w)?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Hand {
    Insert,
    Remove,
    Absent,
}

fn use_item(r: &mut Reader<'_>, w: &mut Writer, hand: Hand) -> Result<()> {
    w.var_i32(r.var_i32()?);
    w.u8(r.u8()?); // trigger
    for _ in 0..3 {
        w.var_i32(r.var_i32()?);
    }
    w.u8(r.u8()?); // face
    w.var_i32(r.var_i32()?); // hotbar
    match hand {
        Hand::Insert => w.u8(0),
        Hand::Remove => {
            if r.u8()? > 1 {
                return Err(DecodeError::Invalid("unknown hand"));
            }
        }
        Hand::Absent => {}
    }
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
    actions(&mut r, &mut w, true)?;
    match kind {
        0 | 1 => {}
        2 => use_item(&mut r, &mut w, Hand::Insert)?,
        3 | 4 => {
            // The remaining layout matches 2193, including the missing hand.
            w.bytes(r.rest());
            return stacks::transaction(w.as_slice());
        }
        _ => return Err(DecodeError::Invalid("unknown transaction type")),
    }
    finish(r, w)
}

pub fn player_input(version: ClientVersion, payload: &[u8]) -> Result<Action> {
    if version.predates(2193) {
        return input(version, payload, Hand::Absent);
    }
    // Cloudburst 2193+ embeds the hand. Pumpkin reads the descriptor directly.
    // Accept host-shaped input too, only after parsing the entire packet.
    input(version, payload, Hand::Remove).or_else(|_| input(version, payload, Hand::Absent))
}

fn input(version: ClientVersion, payload: &[u8], hand: Hand) -> Result<Action> {
    let double = version.predates(2193);
    let mut r = Reader::new(payload);
    r.skip(32)?; // rotation, position, motion and head yaw
    let flags = if !double || r.bool()? {
        r.var_u32()?
    } else {
        0
    };
    if flags > 66 {
        return Err(DecodeError::Invalid("too many input flags"));
    }
    let mut input = [0; 66];
    let mut count = 0;
    for _ in 0..flags {
        match r.var_i32()? {
            65 if double => continue, // preserve legacy suppression of flag 65
            flag @ 0..=65 => {
                input[count] = flag;
                count += 1;
            }
            _ => return Err(DecodeError::Invalid("unknown player input flag")),
        }
    }
    let modes = r.position();
    r.var_u32()?;
    r.var_u32()?;
    r.var_i32()?;
    r.skip(8)?;
    r.var_u64()?;
    r.skip(12)?;
    // Most 2193+ ticks contain neither item use nor a stack request. The
    // remaining fields already match Pumpkin, so avoid allocating a new packet.
    if !double && r.remaining() >= 33 && r.rest().starts_with(&[0, 0]) {
        return Ok(Action::Keep);
    }
    let mut w = Writer::with_capacity(payload.len());
    w.bytes(&payload[..32]);
    w.var_u32(count as u32);
    for &flag in &input[..count] {
        w.var_i32(flag);
    }
    w.bytes(&payload[modes..r.position()]);
    if optional(&mut r, &mut w, double)? {
        legacy_slots(&mut r, &mut w)?;
        if !double || (r.bool()? && r.bool()?) {
            actions(&mut r, &mut w, double)?;
        } else {
            w.var_u32(0);
        }
        use_item(&mut r, &mut w, hand)?;
    }
    if optional(&mut r, &mut w, double)? {
        stack_request(&mut r, &mut w, version.predates(2225))?;
    }
    if optional(&mut r, &mut w, double)? {
        let count = r.var_u32()?;
        w.var_u32(count);
        for _ in 0..count {
            for _ in 0..5 {
                w.var_i32(r.var_i32()?);
            } // action, XYZ and face
        }
    }
    if optional(&mut r, &mut w, double)? {
        w.bytes(r.take(8)?);
    }
    if optional(&mut r, &mut w, double)? {
        w.var_u64(r.var_u64()?);
    }
    w.bytes(r.take(28)?); // analog input, camera and raw movement
    if w.as_slice() == payload {
        return Ok(Action::Keep);
    }
    finish(r, w)
}

pub fn stack_requests(payload: &[u8]) -> Result<Action> {
    let mut r = Reader::new(payload);
    let mut w = Writer::with_capacity(payload.len());
    let count = r.var_u32()?;
    w.var_u32(count);
    for _ in 0..count {
        stack_request(&mut r, &mut w, true)?;
    }
    if w.as_slice() == payload {
        return Ok(Action::Keep);
    }
    finish(r, w)
}

fn stack_request(r: &mut Reader<'_>, w: &mut Writer, shift: bool) -> Result<()> {
    w.var_i32(r.var_i32()?);
    let count = r.var_u32()?;
    w.var_u32(count);
    for _ in 0..count {
        let kind = r.var_u32()?;
        let legacy = r.u8()?;
        // 2225 inserted CraftDiscPress before the two deprecated actions.
        let mapped = if shift && matches!(kind, 16 | 17) {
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
        skip_request_action(r, mapped)?;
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
        7 | 17 => {}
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
        15 | 16 => {
            r.string_bytes()?;
            r.skip(1)?;
        }
        18 => {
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

// Geyser selects Cloudburst's hotfix4 codec for protocol 2168 only.
pub fn set_score(payload: &[u8]) -> Result<Action> {
    let mut r = Reader::new(payload);
    let mut w = Writer::new();
    let mut start = 0;
    for _ in 0..r.var_u32()? {
        let kind = r.var_u32()?;
        r.string_bytes()?; // action type
        r.var_i64()?;
        match kind {
            0 => {
                if r.bool()? {
                    w.bytes(&payload[start..r.position()]);
                    w.bool(true); // inner optional objective name
                    start = r.position();
                    r.string_bytes()?;
                }
            }
            1..=3 => {
                r.string_bytes()?;
                r.skip(4)?;
                if kind == 3 {
                    r.string_bytes()?;
                } else {
                    r.var_i64()?;
                }
            }
            _ => return Err(DecodeError::Invalid("unknown score action")),
        }
    }
    if w.is_empty() {
        return Ok(Action::Keep);
    }
    w.bytes(&payload[start..]);
    finish(r, w)
}
