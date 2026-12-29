//! Pumpkin's CraftingData is a sequence of counted recipe lists. Filtering must
//! never renumber a surviving recipe, including the ones after the static lists.
use crate::bytes::{DecodeError, Reader, Result, Writer};
use crate::{Action, ConnectionState, Context, ItemSet};

#[derive(Clone, Copy)]
enum Section {
    Craft { shaped: bool },
    Multi,
    Smithing { transform: bool },
    Mix { potion: bool },
}

pub fn translate(ctx: &Context, state: &ConnectionState, payload: &[u8]) -> Result<Action> {
    use Section::*;
    let mut r = Reader::new(payload);
    let mut out = Writer::with_capacity(payload.len());
    let mut body = Writer::new();
    for section in [
        Craft { shaped: true },
        Craft { shaped: false },
        Multi,
        Craft { shaped: false }, // user data
        Craft { shaped: false }, // chemistry
        Craft { shaped: true },
        Smithing { transform: true },
        Smithing { transform: false },
        Mix { potion: true },
        Mix { potion: false },
    ] {
        body.truncate(0);
        let mut count = 0;
        for _ in 0..r.var_u32()? {
            let before = body.len();
            if recipe(&mut r, &mut body, section, ctx, state)? {
                count += 1;
            } else {
                body.truncate(before);
            }
        }
        out.var_u32(count);
        out.bytes(body.as_slice());
    }
    // The pinned host emits an empty material reducer list and a clean flag.
    if r.var_u32()? != 0 || r.remaining() != 1 {
        return Err(DecodeError::Invalid("unexpected crafting data tail"));
    }
    out.var_u32(0);
    out.bytes(r.rest());
    Ok(if out.as_slice() == payload {
        Action::Keep
    } else {
        Action::Replace(out.into_vec())
    })
}

fn ingredients(r: &mut Reader<'_>, count: u32, items: &ItemSet) -> Result<bool> {
    let mut known = true;
    for _ in 0..count {
        match r.var_u32()? {
            0 => {}
            1 => {
                let kind = r.string()?;
                let name = r.string()?;
                match kind {
                    "name" => known &= items.knows(name),
                    "item_tag" => {}
                    _ => return Err(DecodeError::Invalid("unknown ingredient kind")),
                }
            }
            _ => return Err(DecodeError::Invalid("unknown ingredient type")),
        }
        r.var_i32()?; // aux
        r.var_i32()?; // count
    }
    Ok(known)
}

fn recipe(
    r: &mut Reader<'_>,
    w: &mut Writer,
    section: Section,
    ctx: &Context,
    state: &ConnectionState,
) -> Result<bool> {
    let mut start = r.rest();
    let mut keep = true;
    let outputs = match section {
        Section::Craft { shaped } => {
            r.string_bytes()?;
            if shaped {
                r.var_i32()?;
                r.var_i32()?;
            }
            let count = r.var_u32()?;
            keep &= ingredients(r, count, &ctx.items)?;
            r.var_u32()?
        }
        Section::Multi => {
            r.skip(16)?;
            0
        }
        Section::Smithing { transform } => {
            r.string_bytes()?;
            keep &= ingredients(r, 3, &ctx.items)?;
            u32::from(transform)
        }
        Section::Mix { potion } => {
            for _ in 0..3 {
                keep &= !state.removed_items.contains(&r.var_i32()?);
                if potion {
                    r.var_i32()?;
                } // metadata
            }
            w.bytes(&start[..start.len() - r.remaining()]);
            return Ok(keep);
        }
    };
    for _ in 0..outputs {
        let id = r.var_i32()?;
        if id == 0 {
            continue;
        }
        keep &= !state.removed_items.contains(&id);
        r.u16_le()?;
        r.var_u32()?;
        let before_block = start.len() - r.remaining();
        let block = r.var_i32()?;
        let mapped = ctx.blocks.map(block);
        if block != mapped {
            w.bytes(&start[..before_block]);
            w.var_i32(mapped);
            start = r.rest();
        }
        r.string_bytes()?;
    }
    match section {
        Section::Craft { shaped } => {
            r.skip(16)?;
            r.string_bytes()?;
            r.var_i32()?;
            if shaped {
                r.bool()?;
            }
            if r.bool()? {
                r.var_i32()?;
                if r.bool()? {
                    let count = r.var_u32()?;
                    keep &= ingredients(r, count, &ctx.items)?;
                }
            }
        }
        Section::Smithing { .. } => {
            r.string_bytes()?;
        }
        _ => {}
    }
    r.var_u32()?; // original recipe network ID
    w.bytes(&start[..start.len() - r.remaining()]);
    Ok(keep)
}
