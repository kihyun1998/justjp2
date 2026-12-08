//! The MQ arithmetic coder of ITU-T T.800 Annex C.
use crate::types::MQC_NUMCTXS;

/// One probability state of the MQ coder.
#[derive(Debug, Clone, Copy)]
pub struct MqcState {
    /// The LPS probability, Qe.
    pub qe: u32,
    /// The next state after an MPS.
    pub nmps: u8,
    /// The next state after an LPS.
    pub nlps: u8,
    /// Whether an LPS swaps the MPS.
    pub switch: bool,
}

/// The 47 probability states: Qe, the next state after an MPS and after an
/// LPS, and whether an LPS swaps the MPS.
pub static MQC_STATES: [MqcState; 47] = [
    MqcState {
        qe: 0x5601,
        nmps: 1,
        nlps: 1,
        switch: true,
    }, //  0
    MqcState {
        qe: 0x3401,
        nmps: 2,
        nlps: 6,
        switch: false,
    }, //  1
    MqcState {
        qe: 0x1801,
        nmps: 3,
        nlps: 9,
        switch: false,
    }, //  2
    MqcState {
        qe: 0x0ac1,
        nmps: 4,
        nlps: 12,
        switch: false,
    }, //  3
    MqcState {
        qe: 0x0521,
        nmps: 5,
        nlps: 29,
        switch: false,
    }, //  4
    MqcState {
        qe: 0x0221,
        nmps: 38,
        nlps: 33,
        switch: false,
    }, //  5
    MqcState {
        qe: 0x5601,
        nmps: 7,
        nlps: 6,
        switch: true,
    }, //  6
    MqcState {
        qe: 0x5401,
        nmps: 8,
        nlps: 14,
        switch: false,
    }, //  7
    MqcState {
        qe: 0x4801,
        nmps: 9,
        nlps: 14,
        switch: false,
    }, //  8
    MqcState {
        qe: 0x3801,
        nmps: 10,
        nlps: 14,
        switch: false,
    }, //  9
    MqcState {
        qe: 0x3001,
        nmps: 11,
        nlps: 17,
        switch: false,
    }, // 10
    MqcState {
        qe: 0x2401,
        nmps: 12,
        nlps: 18,
        switch: false,
    }, // 11
    MqcState {
        qe: 0x1c01,
        nmps: 13,
        nlps: 20,
        switch: false,
    }, // 12
    MqcState {
        qe: 0x1601,
        nmps: 29,
        nlps: 21,
        switch: false,
    }, // 13
    MqcState {
        qe: 0x5601,
        nmps: 15,
        nlps: 14,
        switch: true,
    }, // 14
    MqcState {
        qe: 0x5401,
        nmps: 16,
        nlps: 14,
        switch: false,
    }, // 15
    MqcState {
        qe: 0x5101,
        nmps: 17,
        nlps: 15,
        switch: false,
    }, // 16
    MqcState {
        qe: 0x4801,
        nmps: 18,
        nlps: 16,
        switch: false,
    }, // 17
    MqcState {
        qe: 0x3801,
        nmps: 19,
        nlps: 17,
        switch: false,
    }, // 18
    MqcState {
        qe: 0x3401,
        nmps: 20,
        nlps: 18,
        switch: false,
    }, // 19
    MqcState {
        qe: 0x3001,
        nmps: 21,
        nlps: 19,
        switch: false,
    }, // 20
    MqcState {
        qe: 0x2801,
        nmps: 22,
        nlps: 19,
        switch: false,
    }, // 21
    MqcState {
        qe: 0x2401,
        nmps: 23,
        nlps: 20,
        switch: false,
    }, // 22
    MqcState {
        qe: 0x2201,
        nmps: 24,
        nlps: 21,
        switch: false,
    }, // 23
    MqcState {
        qe: 0x1c01,
        nmps: 25,
        nlps: 22,
        switch: false,
    }, // 24
    MqcState {
        qe: 0x1801,
        nmps: 26,
        nlps: 23,
        switch: false,
    }, // 25
    MqcState {
        qe: 0x1601,
        nmps: 27,
        nlps: 24,
        switch: false,
    }, // 26
    MqcState {
        qe: 0x1401,
        nmps: 28,
        nlps: 25,
        switch: false,
    }, // 27
    MqcState {
        qe: 0x1201,
        nmps: 29,
        nlps: 26,
        switch: false,
    }, // 28
    MqcState {
        qe: 0x1101,
        nmps: 30,
        nlps: 27,
        switch: false,
    }, // 29
    MqcState {
        qe: 0x0ac1,
        nmps: 31,
        nlps: 28,
        switch: false,
    }, // 30
    MqcState {
        qe: 0x09c1,
        nmps: 32,
        nlps: 29,
        switch: false,
    }, // 31
    MqcState {
        qe: 0x08a1,
        nmps: 33,
        nlps: 30,
        switch: false,
    }, // 32
    MqcState {
        qe: 0x0521,
        nmps: 34,
        nlps: 31,
        switch: false,
    }, // 33
    MqcState {
        qe: 0x0441,
        nmps: 35,
        nlps: 32,
        switch: false,
    }, // 34
    MqcState {
        qe: 0x02a1,
        nmps: 36,
        nlps: 33,
        switch: false,
    }, // 35
    MqcState {
        qe: 0x0221,
        nmps: 37,
        nlps: 34,
        switch: false,
    }, // 36
    MqcState {
        qe: 0x0141,
        nmps: 38,
        nlps: 35,
        switch: false,
    }, // 37
    MqcState {
        qe: 0x0111,
        nmps: 39,
        nlps: 36,
        switch: false,
    }, // 38
    MqcState {
        qe: 0x0085,
        nmps: 40,
        nlps: 37,
        switch: false,
    }, // 39
    MqcState {
        qe: 0x0049,
        nmps: 41,
        nlps: 38,
        switch: false,
    }, // 40
    MqcState {
        qe: 0x0025,
        nmps: 42,
        nlps: 39,
        switch: false,
    }, // 41
    MqcState {
        qe: 0x0015,
        nmps: 43,
        nlps: 40,
        switch: false,
    }, // 42
    MqcState {
        qe: 0x0009,
        nmps: 44,
        nlps: 41,
        switch: false,
    }, // 43
    MqcState {
        qe: 0x0005,
        nmps: 45,
        nlps: 42,
        switch: false,
    }, // 44
    MqcState {
        qe: 0x0001,
        nmps: 45,
        nlps: 43,
        switch: false,
    }, // 45
    MqcState {
        qe: 0x5601,
        nmps: 46,
        nlps: 46,
        switch: false,
    }, // 46 (uniform)
];

/// A context: its state index and its MPS.
#[derive(Debug, Clone, Copy, Default)]
pub struct MqcContext {
    pub state: u8,
    pub mps: u8,
}

/// An MQ encoder.
pub struct MqcEncoder {
    buf: Vec<u8>,
    a: u32,
    c: u32,
    ct: u32,
    bp: usize,
    ctxs: [MqcContext; MQC_NUMCTXS],
    cur_ctx: usize,
}

impl MqcEncoder {
    pub fn new() -> Self {
        let mut buf = Vec::with_capacity(1024);
        buf.push(0x00);

        Self {
            buf,
            a: 0x8000,
            c: 0,
            ct: 12,
            bp: 0,
            ctxs: [MqcContext::default(); MQC_NUMCTXS],
            cur_ctx: 0,
        }
    }

    /// Makes `ctx` the current context.
    #[inline]
    pub fn set_cur_ctx(&mut self, ctx: usize) {
        self.cur_ctx = ctx;
    }

    /// Codes `d` in context `ctx`.
    pub fn encode(&mut self, ctx: usize, d: u32) {
        self.cur_ctx = ctx;
        let mps = self.ctxs[ctx].mps as u32;
        if mps == d {
            self.codemps();
        } else {
            self.codelps();
        }
    }

    /// Terminates the codeword.
    pub fn flush(&mut self) {
        self.setbits();
        self.c <<= self.ct;
        self.byteout();
        self.c <<= self.ct;
        self.byteout();

        if self.buf[self.bp] != 0xFF {
            self.bp += 1;
        }
    }

    /// The number of bytes coded.
    pub fn numbytes(&self) -> usize {
        self.bp.saturating_sub(1)
    }

    /// The bytes coded.
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[1..self.bp]
    }

    /// A copy of the bytes coded.
    pub fn to_vec(&self) -> Vec<u8> {
        self.buf[1..self.bp].to_vec()
    }

    /// Start a new codeword segment in an empty buffer, keeping every
    /// context's state (T.800 D.4: termination does not reset the contexts).
    /// Call it after [`MqcEncoder::flush`] once the bytes have been taken.
    pub fn restart_segment(&mut self) {
        let ctxs = self.ctxs;
        *self = Self::new();
        self.ctxs = ctxs;
    }

    /// Puts every context in state 0 with MPS 0.
    pub fn resetstates(&mut self) {
        for ctx in &mut self.ctxs {
            ctx.state = 0;
            ctx.mps = 0;
        }
    }

    /// Sets context `ctxno` to `state` with MPS `mps`.
    pub fn setstate(&mut self, ctxno: usize, mps: u8, state: u8) {
        self.ctxs[ctxno].mps = mps;
        self.ctxs[ctxno].state = state;
    }

    /// Codes the segmentation symbol 1010.
    pub fn segmark(&mut self) {
        for i in 1..5u32 {
            self.encode(18, i % 2);
        }
    }

    /// Starts raw (bypass) coding; call it after [`MqcEncoder::flush`].
    pub fn bypass_init(&mut self) {
        self.c = 0;
        self.ct = 8;
    }

    /// Writes bit `d` in raw mode.
    pub fn bypass_enc(&mut self, d: u32) {
        self.ct -= 1;
        self.c += (d & 1) << self.ct;
        if self.ct == 0 {
            self.bp += 1;
            self.ensure_buf_size();
            self.buf[self.bp] = self.c as u8;
            self.ct = if self.buf[self.bp] == 0xFF { 7 } else { 8 };
            self.c = 0;
        }
    }

    /// Terminates raw coding.
    pub fn bypass_flush(&mut self, erterm: bool) {
        if self.ct < 7 || (self.ct == 7 && (erterm || self.buf[self.bp] != 0xFF)) {
            let mut bit_value = 0u32;
            while self.ct > 0 {
                self.ct -= 1;
                self.c += bit_value << self.ct;
                bit_value = 1 - bit_value;
            }
            self.bp += 1;
            self.ensure_buf_size();
            self.buf[self.bp] = self.c as u8;
        } else if self.ct == 7 && self.buf[self.bp] == 0xFF {
            debug_assert!(!erterm);
            self.bp -= 1;
        } else if self.ct == 8
            && !erterm
            && self.bp >= 2
            && self.buf[self.bp] == 0x7F
            && self.buf[self.bp - 1] == 0xFF
        {
            self.bp -= 2;
        }
        self.bp += 1;
    }

    /// Terminates the codeword with the predictable termination of ERTERM.
    pub fn erterm(&mut self) {
        let mut k = 11i32 - self.ct as i32 + 1;
        while k > 0 {
            self.c <<= self.ct;
            self.ct = 0;
            self.byteout();
            k -= self.ct as i32;
        }
        if self.buf[self.bp] != 0xFF {
            self.byteout();
        }
    }

    /// Starts a new arithmetic-coded segment after [`MqcEncoder::flush`], for RESTART.
    pub fn restart_init(&mut self) {
        self.a = 0x8000;
        self.c = 0;
        self.ct = 12;
        self.bp -= 1;
        if self.buf[self.bp] == 0xFF {
            self.ct = 13;
        }
    }

    fn codemps(&mut self) {
        let ctx = &self.ctxs[self.cur_ctx];
        let qe = MQC_STATES[ctx.state as usize].qe;
        let nmps = MQC_STATES[ctx.state as usize].nmps;

        self.a -= qe;
        if (self.a & 0x8000) == 0 {
            if self.a < qe {
                self.a = qe;
            } else {
                self.c += qe;
            }
            self.ctxs[self.cur_ctx].state = nmps;
            self.renorme();
        } else {
            self.c += qe;
        }
    }

    fn codelps(&mut self) {
        let ctx = &self.ctxs[self.cur_ctx];
        let qe = MQC_STATES[ctx.state as usize].qe;
        let nlps = MQC_STATES[ctx.state as usize].nlps;
        let switch = MQC_STATES[ctx.state as usize].switch;

        self.a -= qe;
        if self.a < qe {
            self.c += qe;
        } else {
            self.a = qe;
        }
        if switch {
            self.ctxs[self.cur_ctx].mps ^= 1;
        }
        self.ctxs[self.cur_ctx].state = nlps;
        self.renorme();
    }

    fn renorme(&mut self) {
        loop {
            self.a <<= 1;
            self.c <<= 1;
            self.ct -= 1;
            if self.ct == 0 {
                self.byteout();
            }
            if (self.a & 0x8000) != 0 {
                break;
            }
        }
    }

    fn byteout(&mut self) {
        if self.buf[self.bp] == 0xFF {
            self.bp += 1;
            self.ensure_buf_size();
            self.buf[self.bp] = (self.c >> 20) as u8;
            self.c &= 0xFFFFF;
            self.ct = 7;
        } else if (self.c & 0x8000000) == 0 {
            self.bp += 1;
            self.ensure_buf_size();
            self.buf[self.bp] = (self.c >> 19) as u8;
            self.c &= 0x7FFFF;
            self.ct = 8;
        } else {
            self.buf[self.bp] += 1;
            if self.buf[self.bp] == 0xFF {
                self.c &= 0x7FFFFFF;
                self.bp += 1;
                self.ensure_buf_size();
                self.buf[self.bp] = (self.c >> 20) as u8;
                self.c &= 0xFFFFF;
                self.ct = 7;
            } else {
                self.bp += 1;
                self.ensure_buf_size();
                self.buf[self.bp] = (self.c >> 19) as u8;
                self.c &= 0x7FFFF;
                self.ct = 8;
            }
        }
    }

    fn setbits(&mut self) {
        let tempc = self.c.wrapping_add(self.a);
        self.c |= 0xFFFF;
        if self.c >= tempc {
            self.c -= 0x8000;
        }
    }

    fn ensure_buf_size(&mut self) {
        while self.bp >= self.buf.len() {
            self.buf.push(0);
        }
    }
}

impl Default for MqcEncoder {
    fn default() -> Self {
        Self::new()
    }
}

/// An MQ decoder.
pub struct MqcDecoder {
    data: Vec<u8>,
    bp: usize,
    a: u32,
    c: u32,
    ct: u32,
    ctxs: [MqcContext; MQC_NUMCTXS],
    cur_ctx: usize,
}

impl MqcDecoder {
    /// A decoder over `data`, initialised as INITDEC (ITU-T T.800 C.3.5).
    pub fn new(data: &[u8]) -> Self {
        let mut buf = Vec::with_capacity(data.len() + 2);
        buf.extend_from_slice(data);
        buf.push(0xFF);
        buf.push(0xFF);

        let mut dec = Self {
            data: buf,
            bp: 0,
            a: 0x8000,
            c: 0,
            ct: 0,
            ctxs: [MqcContext::default(); MQC_NUMCTXS],
            cur_ctx: 0,
        };

        if data.is_empty() {
            dec.c = 0xFF << 16;
        } else {
            dec.c = (dec.data[0] as u32) << 16;
        }

        dec.bytein();
        dec.c <<= 7;
        dec.ct = dec.ct.saturating_sub(7);
        dec.a = 0x8000;

        dec
    }

    /// A decoder over `data` in raw mode.
    pub fn new_raw(data: &[u8]) -> Self {
        let mut buf = Vec::with_capacity(data.len() + 2);
        buf.extend_from_slice(data);
        buf.push(0xFF);
        buf.push(0xFF);

        Self {
            data: buf,
            bp: 0,
            a: 0,
            c: 0,
            ct: 0,
            ctxs: [MqcContext::default(); MQC_NUMCTXS],
            cur_ctx: 0,
        }
    }

    /// Start decoding the codeword segment `data` with the arithmetic decoder
    /// (INITDEC, T.800 C.3.5), keeping every context's state: a terminated
    /// segment does not reset the contexts (D.4).
    pub fn restart(&mut self, data: &[u8]) {
        let ctxs = self.ctxs;
        *self = Self::new(data);
        self.ctxs = ctxs;
    }

    /// Start reading the codeword segment `data` as raw bits, for the passes
    /// the selective arithmetic coding bypass leaves uncoded (T.800 D.6),
    /// keeping every context's state.
    pub fn restart_raw(&mut self, data: &[u8]) {
        let ctxs = self.ctxs;
        *self = Self::new_raw(data);
        self.ctxs = ctxs;
    }

    /// Makes `ctx` the current context.
    #[inline]
    pub fn set_cur_ctx(&mut self, ctx: usize) {
        self.cur_ctx = ctx;
    }

    /// Decodes one bit in context `ctx`.
    pub fn decode(&mut self, ctx: usize) -> u32 {
        self.cur_ctx = ctx;

        let state = self.ctxs[ctx].state as usize;
        let qe = MQC_STATES[state].qe;

        self.a -= qe;
        let d;

        if (self.c >> 16) < qe {
            // LPS exchange
            d = self.lpsexchange();
            self.renormd();
        } else {
            self.c -= qe << 16;
            if (self.a & 0x8000) == 0 {
                // MPS exchange
                d = self.mpsexchange();
                self.renormd();
            } else {
                d = self.ctxs[self.cur_ctx].mps as u32;
            }
        }

        d
    }

    /// Reads one raw bit.
    pub fn raw_decode(&mut self) -> u32 {
        if self.ct == 0 {
            if self.c == 0xFF {
                if self.data[self.bp] > 0x8F {
                    self.c = 0xFF;
                    self.ct = 8;
                } else {
                    self.c = self.data[self.bp] as u32;
                    self.bp += 1;
                    self.ct = 7;
                }
            } else {
                self.c = self.data[self.bp] as u32;
                self.bp += 1;
                self.ct = 8;
            }
        }
        self.ct -= 1;
        (self.c >> self.ct) & 1
    }

    /// Puts every context in state 0 with MPS 0.
    pub fn resetstates(&mut self) {
        for ctx in &mut self.ctxs {
            ctx.state = 0;
            ctx.mps = 0;
        }
    }

    /// Sets context `ctxno` to `state` with MPS `mps`.
    pub fn setstate(&mut self, ctxno: usize, mps: u8, state: u8) {
        self.ctxs[ctxno].mps = mps;
        self.ctxs[ctxno].state = state;
    }

    fn mpsexchange(&mut self) -> u32 {
        let ctx = &self.ctxs[self.cur_ctx];
        let state = ctx.state as usize;
        let qe = MQC_STATES[state].qe;

        if self.a < qe {
            // conditional LPS exchange
            let d = 1 - ctx.mps as u32;
            let nlps = MQC_STATES[state].nlps;
            let switch = MQC_STATES[state].switch;
            if switch {
                self.ctxs[self.cur_ctx].mps ^= 1;
            }
            self.ctxs[self.cur_ctx].state = nlps;
            d
        } else {
            let d = ctx.mps as u32;
            let nmps = MQC_STATES[state].nmps;
            self.ctxs[self.cur_ctx].state = nmps;
            d
        }
    }

    fn lpsexchange(&mut self) -> u32 {
        let ctx = &self.ctxs[self.cur_ctx];
        let state = ctx.state as usize;
        let qe = MQC_STATES[state].qe;

        if self.a < qe {
            self.a = qe;
            let d = ctx.mps as u32;
            let nmps = MQC_STATES[state].nmps;
            self.ctxs[self.cur_ctx].state = nmps;
            d
        } else {
            self.a = qe;
            let d = 1 - ctx.mps as u32;
            let nlps = MQC_STATES[state].nlps;
            let switch = MQC_STATES[state].switch;
            if switch {
                self.ctxs[self.cur_ctx].mps ^= 1;
            }
            self.ctxs[self.cur_ctx].state = nlps;
            d
        }
    }

    fn renormd(&mut self) {
        loop {
            if self.ct == 0 {
                self.bytein();
            }
            self.a <<= 1;
            self.c <<= 1;
            self.ct -= 1;
            if self.a >= 0x8000 {
                break;
            }
        }
    }

    fn bytein(&mut self) {
        let next_byte = self.data[self.bp + 1] as u32;
        if self.data[self.bp] == 0xFF {
            if next_byte > 0x8F {
                self.c += 0xFF00;
                self.ct = 8;
            } else {
                self.bp += 1;
                self.c += next_byte << 9;
                self.ct = 7;
            }
        } else {
            self.bp += 1;
            self.c += next_byte << 8;
            self.ct = 8;
        }
    }
}
