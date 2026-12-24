//! Bit-level reading and writing, most significant bit first.
//!
//! A byte that follows `0xFF` carries seven bits: its most significant bit is
//! a stuffed 0 (ITU-T T.800 B.10.1).
use crate::error::{Jp2Error, Result};

/// Writes bits into bytes, stuffing a 0 bit after each `0xFF`.
pub struct BioWriter {
    buf: Vec<u8>,
    acc: u32,
    bits: u32,
    last_was_ff: bool,
}

impl BioWriter {
    pub fn new() -> Self {
        Self {
            buf: Vec::new(),
            acc: 0,
            bits: 8,
            last_was_ff: false,
        }
    }

    /// Writes one bit.
    #[inline]
    pub fn putbit(&mut self, bit: u32) {
        if self.bits == 0 {
            self.byteout();
        }
        self.bits -= 1;
        self.acc |= (bit & 1) << self.bits;
    }

    /// Writes the low `nbits` bits of `value`, most significant first.
    pub fn write(&mut self, value: u32, nbits: u32) {
        for i in (0..nbits).rev() {
            self.putbit((value >> i) & 1);
        }
    }

    /// Pads to a byte boundary with 0 bits and writes the pending byte.
    ///
    /// After a last `0xFF` it also writes the byte that carries the bit stuffed
    /// after it, since a packet header never ends in `0xFF` (T.800 B.10.1).
    pub fn flush(&mut self) -> Result<()> {
        while self.bits < 8 {
            self.byteout();
        }
        Ok(())
    }

    /// The number of bytes written.
    pub fn numbytes(&self) -> usize {
        self.buf.len()
    }

    /// The bytes written.
    pub fn as_slice(&self) -> &[u8] {
        &self.buf
    }

    /// The bytes written, consuming the writer.
    pub fn into_vec(self) -> Vec<u8> {
        self.buf
    }

    fn byteout(&mut self) {
        let byte = self.acc as u8;
        self.buf.push(byte);
        self.last_was_ff = byte == 0xFF;
        self.acc = 0;
        self.bits = if self.last_was_ff { 7 } else { 8 };
    }
}

impl Default for BioWriter {
    fn default() -> Self {
        Self::new()
    }
}

/// Reads bits from bytes, skipping the bit stuffed after each `0xFF`.
pub struct BioReader<'a> {
    data: &'a [u8],
    pos: usize,
    acc: u32,
    bits: u32,
    last_was_ff: bool,
}

impl<'a> BioReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            acc: 0,
            bits: 0,
            last_was_ff: false,
        }
    }

    /// Reads one bit.
    #[inline]
    pub fn getbit(&mut self) -> Result<u32> {
        if self.bits == 0 {
            self.bytein()?;
        }
        self.bits -= 1;
        Ok((self.acc >> self.bits) & 1)
    }

    /// Reads `nbits` bits, most significant first.
    pub fn read(&mut self, nbits: u32) -> Result<u32> {
        let mut value = 0u32;
        for _ in 0..nbits {
            value = (value << 1) | self.getbit()?;
        }
        Ok(value)
    }

    /// Drops the rest of the current byte.
    ///
    /// When the last byte read was 0xFF, the byte after it carries the bit
    /// stuffed after it (T.800 B.10.1) and belongs to what was read, so it is
    /// consumed too.
    pub fn inalign(&mut self) -> Result<()> {
        if self.last_was_ff {
            self.bytein()?;
        }
        self.bits = 0;
        self.last_was_ff = false;
        Ok(())
    }

    /// The number of bytes read.
    pub fn numbytes(&self) -> usize {
        self.pos
    }

    fn bytein(&mut self) -> Result<()> {
        if self.pos >= self.data.len() {
            return Err(Jp2Error::OutOfBounds {
                offset: self.pos,
                len: 1,
            });
        }
        self.acc = self.data[self.pos] as u32;
        self.pos += 1;
        self.bits = if self.last_was_ff { 7 } else { 8 };
        self.last_was_ff = self.acc == 0xFF;
        Ok(())
    }
}
