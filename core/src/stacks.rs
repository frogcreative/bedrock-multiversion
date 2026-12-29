//! Network stack descriptors (different from CreativeContent item instances).
use crate::bytes::{Reader, Result, Writer};
use crate::{Action, BlockRemap, ConnectionState, ids};

struct Stack<'a> {
    id: i16,
    before_block: &'a [u8],
    block: u32,
    data: &'a [u8],
}

fn read<'a>(r: &mut Reader<'a>) -> Result<Stack<'a>> {
    let start = r.rest();
    let id = r.i16_le()?;
    r.u16_le()?;
    r.var_u32()?; // aux
    if r.bool()? {
        r.var_i32()?; // stack network ID
    }
    let before_block = &start[..start.len() - r.remaining()];
    let block = r.var_u32()?;
    let data = r.string_bytes()?;
    Ok(Stack {
        id,
        before_block,
        block,
        data,
    })
}

pub fn rewrite(
    r: &mut Reader<'_>,
    w: &mut Writer,
    state: &ConnectionState,
    blocks: &BlockRemap,
) -> Result<()> {
    let stack = read(r)?;
    if state.removed_items.contains(&i32::from(stack.id)) {
        w.bytes(&[0; 8]); // empty descriptor, preserving the slot
    } else {
        w.bytes(stack.before_block);
        w.var_u32(blocks.map(stack.block as i32) as u32);
        w.string_bytes(stack.data);
    }
    Ok(())
}

pub(super) fn copy_stack(r: &mut Reader<'_>, w: &mut Writer) -> Result<()> {
    let start = r.rest();
    read(r)?;
    w.bytes(&start[..start.len() - r.remaining()]);
    Ok(())
}

pub(super) fn container_name(r: &mut Reader<'_>) -> Result<()> {
    r.u8()?;
    if r.bool()? {
        r.skip(4)?; // dynamic ID
    }
    Ok(())
}

pub fn inventory(
    id: i32,
    payload: &[u8],
    state: &ConnectionState,
    blocks: &BlockRemap,
) -> Result<Action> {
    let mut r = Reader::new(payload);
    let mut w = Writer::with_capacity(payload.len());
    let count = match id {
        ids::INVENTORY_CONTENT => {
            r.var_u32()?;
            r.var_u32()?
        }
        ids::INVENTORY_SLOT => {
            r.var_u32()?;
            r.var_u32()?;
            if r.bool()? {
                container_name(&mut r)?;
            }
            1 + u32::from(r.bool()?) // optional storage item, then the slot
        }
        ids::ADD_ITEM_ACTOR => {
            r.var_i64()?;
            r.var_u64()?;
            1
        }
        ids::MOB_EQUIPMENT | ids::MOB_ARMOR_EQUIPMENT => {
            r.var_u64()?;
            if id == ids::MOB_EQUIPMENT { 1 } else { 5 }
        }
        _ => return Ok(Action::Keep),
    };
    w.bytes(&payload[..r.position()]);
    for _ in 0..count {
        rewrite(&mut r, &mut w, state, blocks)?;
    }
    if id == ids::INVENTORY_CONTENT {
        let start = r.position();
        container_name(&mut r)?;
        w.bytes(&payload[start..r.position()]);
        rewrite(&mut r, &mut w, state, blocks)?;
    }
    w.bytes(r.rest());
    Ok(if w.as_slice() == payload {
        Action::Keep
    } else {
        Action::Replace(w.into_vec())
    })
}

// 2193 already includes the hand for use-on-block, but not for entity use or release.
pub fn transaction(payload: &[u8]) -> Result<Action> {
    let mut r = Reader::new(payload);
    r.var_i32()?; // legacy request ID
    if r.bool()? {
        for _ in 0..r.var_u32()? {
            r.u8()?;
            r.string_bytes()?; // legacy slot indices
        }
    }
    let kind = r.var_u32()?;
    if !matches!(kind, 3 | 4) {
        return Ok(Action::Keep);
    }
    for _ in 0..r.var_u32()? {
        r.var_u32()?; // source
        if r.bool()? {
            r.u8()?;
        }
        if r.bool()? {
            r.var_u32()?;
        }
        r.var_u32()?; // inventory slot
        read(&mut r)?;
        read(&mut r)?;
    }
    if kind == 3 {
        r.var_u64()?; // target entity
    }
    r.var_i32()?; // action
    r.var_i32()?; // hotbar slot
    let item = r.position();
    read(&mut r)?;
    r.skip(if kind == 3 { 24 } else { 12 })?;
    let mut out = payload.to_vec();
    out.insert(if kind == 3 { item } else { r.position() }, 0); // main hand
    Ok(Action::Replace(out))
}
