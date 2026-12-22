//! Tier-1 EBCOT block coder (ITU-T T.800 Annex D)
//!
//! Per-pixel flag-based implementation for clarity.
//! Implements significance propagation, magnitude refinement, and cleanup passes
//! using MQ arithmetic coding, each pass in the stripe scan of Annex D.1.

use crate::budget::Budget;
use crate::error::{Jp2Error, Result};
use crate::mqc::{MqcDecoder, MqcEncoder};

// ── Context label offsets (Table D.1 / D.2 / D.3) ──

pub const T1_CTXNO_ZC: usize = 0; // 9 contexts (0-8)
pub const T1_CTXNO_SC: usize = 9; // 5 contexts (9-13)
pub const T1_CTXNO_MAG: usize = 14; // 3 contexts (14-16)
pub const T1_CTXNO_AGG: usize = 17; // 1 context
pub const T1_CTXNO_UNI: usize = 18; // 1 context
pub const T1_NUMCTXS: usize = 19;

/// The most bit-planes [`T1::decode_cblk`] decodes in one code-block.
pub const MAX_BITPLANES: u32 = 30;

// ── Code-block style flags ──

bitflags::bitflags! {
    /// Code-block coding style (cblksty) flags.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct CblkStyle: u8 {
        /// BYPASS (LAZY): significance propagation and magnitude refinement
        /// passes from the fifth bit-plane on are raw bits (T.800 D.6).
        const BYPASS  = 0x01;
        /// RESET: the contexts are reset after each coding pass.
        const RESET   = 0x02;
        /// TERMALL: every coding pass is terminated (Table D.8).
        const TERMALL = 0x04;
        /// VSC: vertically causal context formation (T.800 D.7).
        const VSC     = 0x08;
        /// PTERM: predictable termination (D.4.2); it changes only how the
        /// encoder terminates.
        const PTERM   = 0x10;
        /// SEGSYM: a segmentation symbol ends each cleanup pass (D.5).
        const SEGSYM  = 0x20;
    }
}

impl CblkStyle {
    /// Whether coding pass `pass` of a code-block, counted from 0 at its first
    /// cleanup pass, ends a codeword segment: under TERMALL every pass does
    /// (Table D.8); under BYPASS the tenth pass, the fourth cleanup, does, and
    /// after it every raw magnitude refinement pass and every cleanup pass
    /// (Table D.9), that is, wherever the next pass switches between raw and
    /// arithmetic coding. The last pass a code-block has ends one too.
    pub fn terminates_after(self, pass: u32) -> bool {
        self.contains(Self::TERMALL) || self.is_raw(pass) != self.is_raw(pass + 1)
    }

    /// Whether coding pass `pass`, counted as in
    /// [`CblkStyle::terminates_after`], is read as raw bits: a significance
    /// propagation or magnitude refinement pass from the fifth bit-plane on,
    /// under BYPASS (T.800 D.6).
    pub fn is_raw(self, pass: u32) -> bool {
        self.contains(Self::BYPASS) && pass >= 10 && pass % 3 != 0
    }
}

// ── Subband orientation ──

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orient {
    LL = 0,
    HL = 1,
    LH = 2,
    HH = 3,
}

// ── Per-pixel flags ──

#[derive(Debug, Clone, Copy, Default)]
struct CoeffFlags {
    /// sigma: coefficient is significant
    significant: bool,
    /// chi: sign of coefficient (true = negative)
    sign: bool,
    /// mu: has been refined at least once
    refined: bool,
    /// pi: visited in significance propagation pass this bitplane
    visited: bool,
}

// ── Pass info ──

/// Information about one coding pass within a code-block.
#[derive(Debug, Clone)]
pub struct CblkPass {
    /// Cumulative byte count at end of this pass.
    pub rate: usize,
    /// Pass type: 0 = significance propagation, 1 = magnitude refinement, 2 = cleanup.
    pub pass_type: u8,
}

// ── T1 state ──

const NEGATIVE: u32 = 1 << 31;

/// Tier-1 encoder/decoder state for a single code-block.
pub struct T1 {
    pub w: u32,
    pub h: u32,
    /// Coefficient data in sign-magnitude representation.
    /// Bit 31 = sign (1 = negative), bits 0..30 = magnitude.
    pub data: Vec<u32>,
    /// Per-pixel flag grid with 1-pixel border on each side.
    /// Dimensions: flags_stride * (h + 2).
    flags: Vec<CoeffFlags>,
    flags_stride: usize,
    vsc: bool,
    order: Vec<(u32, u32)>,
}

impl T1 {
    pub fn new(w: u32, h: u32) -> Self {
        let (n, f) = Self::lengths(w, h);
        let mut t1 = Self::with_capacity(n as usize, f as usize);
        t1.resize(w, h);
        t1
    }

    fn lengths(w: u32, h: u32) -> (u64, u64) {
        (
            u64::from(w) * u64::from(h),
            (u64::from(w) + 2) * (u64::from(h) + 2),
        )
    }

    fn with_capacity(n: usize, f: usize) -> Self {
        Self {
            w: 0,
            h: 0,
            data: Vec::with_capacity(n),
            flags: Vec::with_capacity(f),
            flags_stride: 2,
            vsc: false,
            order: Vec::with_capacity(n),
        }
    }

    fn resize(&mut self, w: u32, h: u32) {
        let (n, f) = Self::lengths(w, h);
        self.w = w;
        self.h = h;
        self.flags_stride = (w + 2) as usize;
        self.data.clear();
        self.data.resize(n as usize, 0);
        self.flags.clear();
        self.flags.resize(f as usize, CoeffFlags::default());
    }

    /// Makes this a cleared `w` × `h` code-block, reusing its buffers. Where
    /// they are too small, they are reallocated, at the next power of two of
    /// what the block needs and at least what they held, and charged to
    /// `budget` before they are allocated.
    ///
    /// # Errors
    /// `Jp2Error::LimitExceeded` when the larger buffers would pass the limit.
    pub fn reset_for(&mut self, w: u32, h: u32, budget: &mut Budget) -> Result<()> {
        let (n, f) = Self::lengths(w, h);
        let (held_n, held_f) = (self.data.capacity() as u64, self.flags.capacity() as u64);
        if n > held_n || f > held_f {
            let n = n.next_power_of_two().max(held_n);
            let f = f.next_power_of_two().max(held_f);
            budget.charge::<u32>(n)?;
            budget.charge::<CoeffFlags>(f)?;
            budget.charge::<(u32, u32)>(n)?;
            *self = Self::with_capacity(n as usize, f as usize);
        }
        self.resize(w, h);
        Ok(())
    }

    // ── Data conversion ──

    /// Load data from signed integers (two's complement) into sign-magnitude.
    pub fn set_data_from_i32(&mut self, input: &[i32]) {
        assert!(input.len() >= (self.w * self.h) as usize);
        for (i, &v) in input.iter().take((self.w * self.h) as usize).enumerate() {
            if v < 0 {
                self.data[i] = NEGATIVE | ((-v) as u32);
            } else {
                self.data[i] = v as u32;
            }
        }
    }

    /// Extract data as signed integers.
    pub fn get_data_as_i32(&self) -> Vec<i32> {
        self.data.iter().map(|&v| to_signed(v)).collect()
    }

    // ── Bit-plane count ──

    pub fn get_numbps(&self) -> u32 {
        let max_mag = self.data.iter().map(|&v| v & !NEGATIVE).max().unwrap_or(0);
        if max_mag == 0 {
            0
        } else {
            32 - max_mag.leading_zeros()
        }
    }

    // ── Flag access helpers ──

    #[inline]
    fn fi(&self, x: u32, y: u32) -> usize {
        (y + 1) as usize * self.flags_stride + (x + 1) as usize
    }

    #[inline]
    fn di(&self, x: u32, y: u32) -> usize {
        y as usize * self.w as usize + x as usize
    }

    #[inline]
    fn sees_south(&self, y: u32) -> bool {
        !(self.vsc && y % 4 == 3)
    }

    fn has_significant_neighbor(&self, x: u32, y: u32) -> bool {
        let fi = self.fi(x, y);
        let s = self.flags_stride;
        let f = &self.flags;
        f[fi - s - 1].significant
            || f[fi - s].significant
            || f[fi - s + 1].significant
            || f[fi - 1].significant
            || f[fi + 1].significant
            || (self.sees_south(y)
                && (f[fi + s - 1].significant
                    || f[fi + s].significant
                    || f[fi + s + 1].significant))
    }

    /// Update flags after a coefficient becomes significant.
    pub fn update_flags(&mut self, x: u32, y: u32, sign: bool) {
        let fi = self.fi(x, y);
        self.flags[fi].significant = true;
        self.flags[fi].sign = sign;
    }

    // ── Context computation ──

    /// Zero-coding context (Table D.1).
    pub fn get_zc_ctx(&self, x: u32, y: u32, orient: Orient) -> usize {
        let fi = self.fi(x, y);
        let s = self.flags_stride;
        let sig = |i: usize| u32::from(self.flags[i].significant);
        let south = u32::from(self.sees_south(y));

        let sig_n = sig(fi - s);
        let sig_s = south * sig(fi + s);
        let sig_w = sig(fi - 1);
        let sig_e = sig(fi + 1);
        let sum_d = sig(fi - s - 1) + sig(fi - s + 1) + south * (sig(fi + s - 1) + sig(fi + s + 1));

        let ctx = match orient {
            Orient::LL | Orient::LH => zc_ctx_hv(sig_w + sig_e, sig_n + sig_s, sum_d),
            Orient::HL => zc_ctx_hv(sig_n + sig_s, sig_w + sig_e, sum_d),
            Orient::HH => {
                let sum_hv = sig_n + sig_s + sig_e + sig_w;
                match (sum_d, sum_hv) {
                    (d, _) if d >= 3 => 8,
                    (2, hv) if hv >= 1 => 7,
                    (2, _) => 6,
                    (1, hv) if hv >= 2 => 5,
                    (1, 1) => 4,
                    (1, _) => 3,
                    (_, hv) if hv >= 2 => 2,
                    (_, 1) => 1,
                    _ => 0,
                }
            }
        };

        T1_CTXNO_ZC + ctx
    }

    /// Sign-coding context and sign prediction bit (Tables D.2 and D.3).
    ///
    /// Returns (context_index, xor_bit). The decoded sign bit is the arithmetic
    /// decoder's output XOR `xor_bit`; the encoder codes `sign XOR xor_bit`.
    pub fn get_sc_ctx_and_spb(&self, x: u32, y: u32) -> (usize, u32) {
        let fi = self.fi(x, y);
        let s = self.flags_stride;
        let contrib = |i: usize| -> i32 {
            let f = self.flags[i];
            if !f.significant {
                0
            } else if f.sign {
                -1
            } else {
                1
            }
        };
        let south = if self.sees_south(y) {
            contrib(fi + s)
        } else {
            0
        };

        let h = (contrib(fi - 1) + contrib(fi + 1)).signum();
        let v = (contrib(fi - s) + south).signum();

        let (label, xor_bit) = match (h, v) {
            (1, 1) => (13, 0u32),
            (1, 0) => (12, 0),
            (1, -1) => (11, 0),
            (0, 1) => (10, 0),
            (0, 0) => (9, 0),
            (0, -1) => (10, 1),
            (-1, 1) => (11, 1),
            (-1, 0) => (12, 1),
            _ => (13, 1),
        };

        (T1_CTXNO_SC + label - 9, xor_bit)
    }

    /// Magnitude refinement context (Table D.4).
    pub fn get_mag_ctx(&self, x: u32, y: u32) -> usize {
        let fi = self.fi(x, y);
        if self.flags[fi].refined {
            T1_CTXNO_MAG + 2
        } else if self.has_significant_neighbor(x, y) {
            T1_CTXNO_MAG + 1
        } else {
            T1_CTXNO_MAG
        }
    }

    // ── Reset helpers ──

    fn reset_flags(&mut self) {
        for f in &mut self.flags {
            *f = CoeffFlags::default();
        }
    }

    fn init_mqc_contexts_enc(mqc: &mut MqcEncoder) {
        mqc.resetstates();
        mqc.setstate(T1_CTXNO_UNI, 0, 46); // Uniform context
        mqc.setstate(T1_CTXNO_AGG, 0, 3); // Aggregation context
        mqc.setstate(T1_CTXNO_ZC, 0, 4); // ZC context 0
    }

    fn init_mqc_contexts_dec(mqc: &mut MqcDecoder) {
        mqc.resetstates();
        mqc.setstate(T1_CTXNO_UNI, 0, 46);
        mqc.setstate(T1_CTXNO_AGG, 0, 3);
        mqc.setstate(T1_CTXNO_ZC, 0, 4);
    }

    fn stripe_order_into(&self, order: &mut Vec<(u32, u32)>) {
        order.clear();
        for y0 in (0..self.h).step_by(4) {
            let y1 = (y0 + 4).min(self.h);
            for x in 0..self.w {
                for y in y0..y1 {
                    order.push((x, y));
                }
            }
        }
    }

    // ── Encode ──

    /// Encode a code-block. Returns encoded bytes and per-pass information.
    ///
    /// `cblksty` controls coding modes (BYPASS, RESET, TERMALL, etc.).
    /// Pass `CblkStyle::empty()` for default (MQC-only, no termination).
    pub fn encode_cblk(&mut self, orient: Orient, cblksty: CblkStyle) -> (Vec<u8>, Vec<CblkPass>) {
        self.start_block(cblksty);
        let mut mqc = MqcEncoder::new();
        Self::init_mqc_contexts_enc(&mut mqc);

        let mut bytes = Vec::new();
        let mut coded = Vec::new();
        let mut passes = coding_passes(self.get_numbps()).peekable();
        while let Some((kind, plane)) = passes.next() {
            self.code_pass(&mut mqc, kind, plane, orient);
            if cblksty.contains(CblkStyle::RESET) {
                Self::init_mqc_contexts_enc(&mut mqc);
            }
            if cblksty.contains(CblkStyle::TERMALL) || passes.peek().is_none() {
                mqc.flush();
                bytes.extend_from_slice(mqc.as_bytes());
                mqc.restart_segment();
            }
            coded.push(CblkPass {
                rate: bytes.len() + mqc.numbytes(),
                pass_type: kind as u8,
            });
        }
        (bytes, coded)
    }

    fn start_block(&mut self, cblksty: CblkStyle) {
        self.reset_flags();
        self.vsc = cblksty.contains(CblkStyle::VSC);
        let mut order = std::mem::take(&mut self.order);
        self.stripe_order_into(&mut order);
        self.order = order;
    }

    fn code_pass<C: SymbolCoder>(
        &mut self,
        coder: &mut C,
        kind: PassKind,
        plane: u32,
        orient: Orient,
    ) {
        match kind {
            PassKind::SignificancePropagation => self.significance_pass(coder, plane, orient),
            PassKind::MagnitudeRefinement => self.refinement_pass(coder, plane),
            PassKind::Cleanup => self.cleanup_pass(coder, plane, orient),
        }
    }

    fn significance_pass<C: SymbolCoder>(&mut self, coder: &mut C, plane: u32, orient: Orient) {
        for i in 0..self.order.len() {
            let (x, y) = self.order[i];
            let fi = self.fi(x, y);
            if self.flags[fi].significant {
                continue;
            }
            let ctx = self.get_zc_ctx(x, y, orient);
            if ctx == T1_CTXNO_ZC {
                continue;
            }
            self.flags[fi].visited = true;
            if coder.symbol(ctx, self.magnitude_bit(x, y, plane)) == 1 {
                self.make_significant(coder, x, y, plane);
            }
        }
    }

    fn refinement_pass<C: SymbolCoder>(&mut self, coder: &mut C, plane: u32) {
        for i in 0..self.order.len() {
            let (x, y) = self.order[i];
            let fi = self.fi(x, y);
            if !self.flags[fi].significant || self.flags[fi].visited {
                continue;
            }
            let bit = coder.symbol(self.get_mag_ctx(x, y), self.magnitude_bit(x, y, plane));
            self.flags[fi].refined = true;
            let di = self.di(x, y);
            C::refine(&mut self.data[di], plane, bit);
        }
    }

    fn cleanup_pass<C: SymbolCoder>(&mut self, coder: &mut C, plane: u32, orient: Orient) {
        let mut column = 0;
        while column < self.order.len() {
            let (x, top) = self.order[column];
            let rows = (self.h - top).min(4);
            column += rows as usize;

            let mut remaining = top..top + rows;
            if rows == 4 && self.column_has_zero_contexts(x, top) {
                let run = (0..4).find(|r| self.magnitude_bit(x, top + r, plane) == 1);
                if coder.symbol(T1_CTXNO_AGG, u32::from(run.is_some())) == 0 {
                    continue;
                }
                let run = run.unwrap_or(0);
                let msb = coder.symbol(T1_CTXNO_UNI, run >> 1);
                let lsb = coder.symbol(T1_CTXNO_UNI, run & 1);
                let first = top + (msb << 1 | lsb);
                self.make_significant(coder, x, first, plane);
                remaining.start = first + 1;
            }

            for y in remaining {
                let fi = self.fi(x, y);
                if !self.flags[fi].significant && !self.flags[fi].visited {
                    let ctx = self.get_zc_ctx(x, y, orient);
                    if coder.symbol(ctx, self.magnitude_bit(x, y, plane)) == 1 {
                        self.make_significant(coder, x, y, plane);
                    }
                }
                self.flags[fi].visited = false;
            }
        }
    }

    fn make_significant<C: SymbolCoder>(&mut self, coder: &mut C, x: u32, y: u32, plane: u32) {
        let di = self.di(x, y);
        let negative = self.data[di] & NEGATIVE != 0;
        let sign = coder.sign(|| self.get_sc_ctx_and_spb(x, y), u32::from(negative));
        self.update_flags(x, y, sign == 1);
        C::reveal(&mut self.data[di], plane, sign);
    }

    #[inline]
    fn magnitude_bit(&self, x: u32, y: u32, plane: u32) -> u32 {
        (self.data[self.di(x, y)] >> plane) & 1
    }

    fn column_has_zero_contexts(&self, x: u32, top: u32) -> bool {
        let above_left = self.fi(x, top) - self.flags_stride - 1;
        let rows_seen = 5 + usize::from(self.sees_south(top + 3));
        (0..rows_seen).all(|row| {
            let at = above_left + row * self.flags_stride;
            self.flags[at..at + 3].iter().all(|f| !f.significant)
        })
    }

    // ── Decode ──

    /// Decode a code-block.
    ///
    /// `data` — encoded byte stream
    /// `num_passes` — total number of coding passes to decode
    /// `orient` — subband orientation
    /// `roishift` — the Maxshift scaling value `s` of an RGN marker segment
    /// (T.800 A.6.3), 0 without one
    /// `numbps` — number of bit-planes coded for this block: `Mb + roishift`
    /// (T.800 H-3) minus the zero bit-planes
    /// `cblksty` — code-block style flags; each is honoured
    /// `segments` — the byte length of each codeword segment of `data`, in
    /// order, where [`CblkStyle::terminates_after`] ends them; when it lists
    /// fewer than the passes need, the rest of `data` is the next segment
    ///
    /// The decoded values follow T.800 E.1.2.2 with r = 1/2: a coefficient
    /// whose every bit-plane was decoded is exact, and one whose lowest decoded
    /// bit-plane is `b > 0` is reconstructed half-way into the interval left
    /// open below it. With a `roishift` the coefficients are realigned first
    /// as T.800 H.1 says: one of `2^roishift` or more is an ROI coefficient,
    /// shifted down by `roishift`, and any other is background, kept.
    ///
    /// # Errors
    /// `InvalidData` when `numbps` exceeds [`MAX_BITPLANES`], the most a
    /// sign-magnitude `i32` sample can carry with the half-step this needs.
    #[allow(clippy::too_many_arguments)]
    pub fn decode_cblk(
        &mut self,
        data: &[u8],
        num_passes: u32,
        orient: Orient,
        roishift: u32,
        numbps: u32,
        cblksty: CblkStyle,
        segments: &[usize],
    ) -> Result<()> {
        self.decode_cblk_doubled(
            data, num_passes, orient, roishift, numbps, cblksty, segments,
        )?;
        self.map_magnitudes(|doubled| doubled >> 1);
        Ok(())
    }

    fn map_magnitudes(&mut self, f: impl Fn(u32) -> u32) {
        for v in &mut self.data {
            *v = (*v & NEGATIVE) | f(*v & !NEGATIVE);
        }
    }

    /// Decode a code-block as [`T1::decode_cblk`] does, but leave each
    /// magnitude doubled and not truncated: `2|q| + 2^(Mb − Nb)` for a
    /// coefficient that became significant, where `Mb − Nb` is its lowest
    /// decoded bit-plane, and 0 for one that did not. Half of it is the
    /// T.800 Equation E-6 reconstruction with r = 1/2 in units of the
    /// sub-band's quantization step.
    ///
    /// # Errors
    /// As [`T1::decode_cblk`].
    #[allow(clippy::too_many_arguments)]
    pub fn decode_cblk_doubled(
        &mut self,
        data: &[u8],
        num_passes: u32,
        orient: Orient,
        roishift: u32,
        numbps: u32,
        cblksty: CblkStyle,
        segments: &[usize],
    ) -> Result<()> {
        if numbps > MAX_BITPLANES {
            return Err(Jp2Error::InvalidData(format!(
                "code-block with {numbps} bit-planes; at most {MAX_BITPLANES} are decoded"
            )));
        }
        self.start_block(cblksty);
        self.data.fill(0);

        let mut segments = Segments {
            lengths: segments,
            rest: data,
        };
        let mut mqc = MqcDecoder::new(segments.next());
        Self::init_mqc_contexts_dec(&mut mqc);

        for (pass, (kind, plane)) in (0..num_passes).zip(coding_passes(numbps)) {
            let raw = cblksty.is_raw(pass);
            if pass > 0 && cblksty.terminates_after(pass - 1) {
                if raw {
                    mqc.restart_raw(segments.next());
                } else {
                    mqc.restart(segments.next());
                }
            }
            if raw {
                self.code_pass(&mut Reader::<true>(&mut mqc), kind, plane, orient);
            } else {
                self.code_pass(&mut Reader::<false>(&mut mqc), kind, plane, orient);
            }
            if cblksty.contains(CblkStyle::SEGSYM) && matches!(kind, PassKind::Cleanup) {
                for _ in 0..4 {
                    mqc.decode(T1_CTXNO_UNI);
                }
            }
            if cblksty.contains(CblkStyle::RESET) {
                Self::init_mqc_contexts_dec(&mut mqc);
            }
        }

        if roishift > 0 {
            self.map_magnitudes(|doubled| realign_roi(doubled, roishift));
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum PassKind {
    SignificancePropagation = 0,
    MagnitudeRefinement = 1,
    Cleanup = 2,
}

fn coding_passes(numbps: u32) -> impl Iterator<Item = (PassKind, u32)> {
    let first = numbps.checked_sub(1).map(|top| (PassKind::Cleanup, top));
    let following = (0..numbps.saturating_sub(1)).rev().flat_map(|plane| {
        [
            (PassKind::SignificancePropagation, plane),
            (PassKind::MagnitudeRefinement, plane),
            (PassKind::Cleanup, plane),
        ]
    });
    first.into_iter().chain(following)
}

struct Segments<'a> {
    lengths: &'a [usize],
    rest: &'a [u8],
}

impl<'a> Segments<'a> {
    fn next(&mut self) -> &'a [u8] {
        let mut len = self.rest.len();
        if let Some((&first, others)) = self.lengths.split_first() {
            len = len.min(first);
            self.lengths = others;
        }
        let (segment, rest) = self.rest.split_at(len);
        self.rest = rest;
        segment
    }
}

trait SymbolCoder {
    fn symbol(&mut self, ctx: usize, to_encode: u32) -> u32;
    fn sign(&mut self, context: impl FnOnce() -> (usize, u32), to_encode: u32) -> u32;
    fn reveal(coefficient: &mut u32, plane: u32, sign: u32);
    fn refine(coefficient: &mut u32, plane: u32, bit: u32);
}

impl SymbolCoder for MqcEncoder {
    fn symbol(&mut self, ctx: usize, to_encode: u32) -> u32 {
        self.encode(ctx, to_encode);
        to_encode
    }

    fn sign(&mut self, context: impl FnOnce() -> (usize, u32), to_encode: u32) -> u32 {
        let (ctx, xor_bit) = context();
        self.encode(ctx, to_encode ^ xor_bit);
        to_encode
    }

    fn reveal(_: &mut u32, _: u32, _: u32) {}

    fn refine(_: &mut u32, _: u32, _: u32) {}
}

struct Reader<'a, const RAW: bool>(&'a mut MqcDecoder);

impl<const RAW: bool> SymbolCoder for Reader<'_, RAW> {
    #[inline]
    fn symbol(&mut self, ctx: usize, _: u32) -> u32 {
        if RAW {
            self.0.raw_decode()
        } else {
            self.0.decode(ctx)
        }
    }

    #[inline]
    fn sign(&mut self, context: impl FnOnce() -> (usize, u32), _: u32) -> u32 {
        if RAW {
            self.0.raw_decode()
        } else {
            let (ctx, xor_bit) = context();
            self.0.decode(ctx) ^ xor_bit
        }
    }

    #[inline]
    fn reveal(coefficient: &mut u32, plane: u32, sign: u32) {
        let sign_bit = if sign == 1 { NEGATIVE } else { 0 };
        *coefficient = sign_bit | 0b11 << plane;
    }

    #[inline]
    fn refine(coefficient: &mut u32, plane: u32, bit: u32) {
        if bit == 1 {
            *coefficient += 1 << plane;
        } else {
            *coefficient -= 1 << plane;
        }
    }
}

fn realign_roi(doubled: u32, shift: u32) -> u32 {
    if doubled == 0 {
        return 0;
    }
    let lowest = doubled.trailing_zeros();
    if lowest > shift {
        doubled >> shift
    } else if let Some(roi @ 1..) = doubled.checked_shr(shift + 1) {
        roi << 1 | 1
    } else {
        doubled
    }
}

/// A coefficient in sign-magnitude form (bit 31 the sign) as an `i32`.
pub fn to_signed(v: u32) -> i32 {
    let mag = (v & !NEGATIVE) as i32;
    if v & NEGATIVE != 0 {
        -mag
    } else {
        mag
    }
}

fn zc_ctx_hv(h: u32, v: u32, d: u32) -> usize {
    match (h, v, d) {
        (2, _, _) => 8,
        (1, v, _) if v >= 1 => 7,
        (1, 0, d) if d >= 1 => 6,
        (1, _, _) => 5,
        (0, 2, _) => 4,
        (0, 1, _) => 3,
        (0, 0, d) if d >= 2 => 2,
        (0, 0, 1) => 1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_creates_correct_sizes() {
        let t = T1::new(4, 4);
        assert_eq!(t.data.len(), 16);
        assert_eq!(t.flags.len(), 6 * 6);
        assert_eq!(t.flags_stride, 6);
    }

    #[test]
    fn mag_context_after_the_first_refinement_is_16() {
        let mut t = T1::new(3, 3);
        let fi = t.fi(1, 1);
        t.flags[fi].refined = true;
        assert_eq!(t.get_mag_ctx(1, 1), T1_CTXNO_MAG + 2);
        t.update_flags(0, 0, false);
        assert_eq!(t.get_mag_ctx(1, 1), T1_CTXNO_MAG + 2);
    }

    #[test]
    fn stripe_order_is_four_rows_column_by_column() {
        let t = T1::new(3, 6);
        let mut order = Vec::new();
        t.stripe_order_into(&mut order);
        assert_eq!(
            order,
            [
                (0, 0),
                (0, 1),
                (0, 2),
                (0, 3),
                (1, 0),
                (1, 1),
                (1, 2),
                (1, 3),
                (2, 0),
                (2, 1),
                (2, 2),
                (2, 3),
                (0, 4),
                (0, 5),
                (1, 4),
                (1, 5),
                (2, 4),
                (2, 5),
            ]
        );
    }

    #[test]
    fn test_data_roundtrip_i32() {
        let mut t = T1::new(2, 2);
        let input = vec![10, -20, 0, 30];
        t.set_data_from_i32(&input);
        let output = t.get_data_as_i32();
        assert_eq!(output, input);
    }
}
