use crate::bytes::{DecodeError, Reader, Result};

const MAX_DEPTH: u32 = 64;

/// Advances past one named root tag in Bedrock network NBT (little-endian, varint numbers).
pub fn skip_network_nbt(r: &mut Reader<'_>) -> Result<()> {
    let tag = r.u8()?;
    if tag == 0 {
        return Ok(());
    }
    r.string_bytes()?;
    skip_payload(r, tag, 0)
}

fn length(r: &mut Reader<'_>) -> Result<usize> {
    let len = r.var_i32()?;
    usize::try_from(len).map_err(|_| DecodeError::Invalid("negative nbt length"))
}

fn skip_payload(r: &mut Reader<'_>, tag: u8, depth: u32) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(DecodeError::Invalid("nbt nesting is too deep"));
    }
    match tag {
        1 => r.skip(1),
        2 => r.skip(2),
        3 => r.var_i32().map(|_| ()),
        4 => r.var_i64().map(|_| ()),
        5 => r.skip(4),
        6 => r.skip(8),
        7 => {
            let len = length(r)?;
            r.skip(len)
        }
        8 => r.string_bytes().map(|_| ()),
        9 => {
            let inner = r.u8()?;
            let count = length(r)?;
            if inner == 0 && count > 0 {
                return Err(DecodeError::Invalid("nbt list of end tags"));
            }
            for _ in 0..count {
                skip_payload(r, inner, depth + 1)?;
            }
            Ok(())
        }
        10 => loop {
            let inner = r.u8()?;
            if inner == 0 {
                return Ok(());
            }
            r.string_bytes()?;
            skip_payload(r, inner, depth + 1)?;
        },
        11 => {
            for _ in 0..length(r)? {
                r.var_i32()?;
            }
            Ok(())
        }
        12 => {
            for _ in 0..length(r)? {
                r.var_i64()?;
            }
            Ok(())
        }
        _ => Err(DecodeError::Invalid("unknown nbt tag")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_nested_compound() {
        // compound "" { int "a" = 5 ; list "l" of 2 bytes ; compound "c" {} }
        let data = [
            10, 0, // root, empty name
            3, 1, b'a', 10, // int a = zigzag(5)
            9, 1, b'l', 1, 4, 7, 8, // list of byte, count zigzag(2)
            10, 1, b'c', 0,  // empty nested compound
            0,  // end of root
            99, // trailing byte that must stay unread
        ];
        let mut r = Reader::new(&data);
        skip_network_nbt(&mut r).unwrap();
        assert_eq!(r.rest(), &[99]);
    }

    #[test]
    fn rejects_unknown_tags() {
        let mut r = Reader::new(&[10, 0, 42, 1, b'x']);
        assert!(skip_network_nbt(&mut r).is_err());
    }
}
