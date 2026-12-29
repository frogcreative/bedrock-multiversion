use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    Eof,
    VarIntTooLong,
    Invalid(&'static str),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Eof => f.write_str("unexpected end of packet"),
            Self::VarIntTooLong => f.write_str("varint is too long"),
            Self::Invalid(why) => write!(f, "invalid packet: {why}"),
        }
    }
}

impl std::error::Error for DecodeError {}

pub type Result<T> = std::result::Result<T, DecodeError>;

pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    pub fn rest(&self) -> &'a [u8] {
        &self.buf[self.pos..]
    }

    pub fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(len).ok_or(DecodeError::Eof)?;
        if end > self.buf.len() {
            return Err(DecodeError::Eof);
        }
        let out = &self.buf[self.pos..end];
        self.pos = end;
        Ok(out)
    }

    pub fn skip(&mut self, len: usize) -> Result<()> {
        self.take(len).map(|_| ())
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    pub fn bool(&mut self) -> Result<bool> {
        Ok(self.u8()? != 0)
    }

    pub fn u16_le(&mut self) -> Result<u16> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn i16_le(&mut self) -> Result<i16> {
        let b = self.take(2)?;
        Ok(i16::from_le_bytes([b[0], b[1]]))
    }

    pub fn var_u32(&mut self) -> Result<u32> {
        let mut value = 0u32;
        for shift in (0..35).step_by(7) {
            let byte = self.u8()?;
            if shift == 28 && byte > 0x0f {
                return Err(DecodeError::VarIntTooLong);
            }
            value |= u32::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(DecodeError::VarIntTooLong)
    }

    pub fn var_i32(&mut self) -> Result<i32> {
        let raw = self.var_u32()?;
        Ok(((raw >> 1) as i32) ^ -((raw & 1) as i32))
    }

    pub fn var_u64(&mut self) -> Result<u64> {
        let mut value = 0u64;
        for shift in (0..70).step_by(7) {
            let byte = self.u8()?;
            if shift == 63 && byte > 0x01 {
                return Err(DecodeError::VarIntTooLong);
            }
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(DecodeError::VarIntTooLong)
    }

    pub fn var_i64(&mut self) -> Result<i64> {
        let raw = self.var_u64()?;
        Ok(((raw >> 1) as i64) ^ -((raw & 1) as i64))
    }

    pub fn string_bytes(&mut self) -> Result<&'a [u8]> {
        let len = self.var_u32()? as usize;
        self.take(len)
    }

    pub fn string(&mut self) -> Result<&'a str> {
        std::str::from_utf8(self.string_bytes()?)
            .map_err(|_| DecodeError::Invalid("string is not utf-8"))
    }
}

#[derive(Default)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            buf: Vec::with_capacity(capacity),
        }
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.buf
    }

    pub(crate) fn truncate(&mut self, len: usize) {
        self.buf.truncate(len);
    }

    pub fn into_vec(self) -> Vec<u8> {
        self.buf
    }

    pub fn bytes(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    pub fn u8(&mut self, value: u8) {
        self.buf.push(value);
    }

    pub fn bool(&mut self, value: bool) {
        self.buf.push(u8::from(value));
    }

    pub fn u16_le(&mut self, value: u16) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    pub fn var_u32(&mut self, mut value: u32) {
        loop {
            let byte = (value & 0x7f) as u8;
            value >>= 7;
            if value == 0 {
                self.buf.push(byte);
                return;
            }
            self.buf.push(byte | 0x80);
        }
    }

    pub fn var_i32(&mut self, value: i32) {
        self.var_u32(((value << 1) ^ (value >> 31)) as u32);
    }

    pub fn var_u64(&mut self, mut value: u64) {
        loop {
            let byte = (value & 0x7f) as u8;
            value >>= 7;
            if value == 0 {
                self.buf.push(byte);
                return;
            }
            self.buf.push(byte | 0x80);
        }
    }

    pub fn string_bytes(&mut self, data: &[u8]) {
        self.var_u32(data.len() as u32);
        self.bytes(data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varints_round_trip() {
        let mut w = Writer::new();
        w.var_u32(0);
        w.var_u32(300);
        w.var_u32(u32::MAX);
        w.var_i32(-1);
        w.var_i32(i32::MIN);
        w.var_u64(u64::MAX);
        let data = w.into_vec();
        let mut r = Reader::new(&data);
        assert_eq!(r.var_u32().unwrap(), 0);
        assert_eq!(r.var_u32().unwrap(), 300);
        assert_eq!(r.var_u32().unwrap(), u32::MAX);
        assert_eq!(r.var_i32().unwrap(), -1);
        assert_eq!(r.var_i32().unwrap(), i32::MIN);
        assert_eq!(r.var_u64().unwrap(), u64::MAX);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn rejects_overflow_in_the_final_varint_byte() {
        let mut r = Reader::new(&[0x80, 0x80, 0x80, 0x80, 0x10]);
        assert_eq!(r.var_u32(), Err(DecodeError::VarIntTooLong));

        let mut bytes = [0x80; 10];
        bytes[9] = 2;
        assert_eq!(
            Reader::new(&bytes).var_u64(),
            Err(DecodeError::VarIntTooLong)
        );
    }

    #[test]
    fn truncated_input_is_an_error() {
        let mut r = Reader::new(&[0x80]);
        assert_eq!(r.var_u32(), Err(DecodeError::Eof));
        let mut r = Reader::new(&[0x80, 0x80, 0x80, 0x80, 0x80]);
        assert_eq!(r.var_u32(), Err(DecodeError::VarIntTooLong));
    }
}
