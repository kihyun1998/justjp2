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
                self.data[i] = (1u32 << 31) | ((-v) as u32);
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
        let max_mag = self
            .data
            .iter()
            .map(|&v| v & 0x7FFF_FFFF)
            .max()
            .unwrap_or(0);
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

    fn clear_visited(&mut self) {
        for f in &mut self.flags {
            f.visited = false;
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

    fn stripe_order(&self) -> Vec<(u32, u32)> {
        let mut order = Vec::new();
        self.stripe_order_into(&mut order);
        order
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
        let numbps = self.get_numbps();
        if numbps == 0 {
            return (Vec::new(), Vec::new());
        }

        self.reset_flags();
        self.vsc = cblksty.contains(CblkStyle::VSC);

        let termall = cblksty.contains(CblkStyle::TERMALL);
        let reset = cblksty.contains(CblkStyle::RESET);

        let mut all_bytes: Vec<u8> = Vec::new();
        let mut mqc = MqcEncoder::new();
        Self::init_mqc_contexts_enc(&mut mqc);

        let mut passes = Vec::new();
        let mut passtype: u8 = 2;
        let mut bpno = numbps - 1;
        let total_passes = 3 * numbps - 2;

        for passno in 0..total_passes {
            let is_last_pass = passno == total_passes - 1;

            match passtype {
                0 => self.enc_sigpass(&mut mqc, bpno, orient),
                1 => self.enc_refpass(&mut mqc, bpno),
                2 => self.enc_clnpass(&mut mqc, bpno, orient),
                _ => unreachable!(),
            }

            if termall {
                mqc.flush();
                all_bytes.extend_from_slice(mqc.as_bytes());
                passes.push(CblkPass {
                    rate: all_bytes.len(),
                    pass_type: passtype,
                });
                if !is_last_pass {
                    mqc.restart_segment();
                }
            } else {
                passes.push(CblkPass {
                    rate: 0, // filled after final flush
                    pass_type: passtype,
                });
            }

            if reset {
                Self::init_mqc_contexts_enc(&mut mqc);
            }

            passtype += 1;
            if passtype == 3 {
                passtype = 0;
                if bpno == 0 {
                    break;
                }
                bpno -= 1;
            }
        }

        if termall {
            (all_bytes, passes)
        } else {
            mqc.flush();
            let encoded = mqc.to_vec();
            let final_rate = encoded.len();
            for p in &mut passes {
                p.rate = final_rate;
            }
            (encoded, passes)
        }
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
        for d in &mut self.data {
            let sign = *d & (1u32 << 31);
            *d = sign | ((*d & 0x7FFF_FFFF) >> 1);
        }
        Ok(())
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
        self.reset_flags();
        self.vsc = cblksty.contains(CblkStyle::VSC);
        self.data.fill(0);
        if num_passes == 0 || numbps == 0 {
            return Ok(());
        }
        if numbps > MAX_BITPLANES {
            return Err(Jp2Error::InvalidData(format!(
                "code-block has {numbps} bit-planes, more than {MAX_BITPLANES}"
            )));
        }

        let segment = |index: usize, start: usize| -> &[u8] {
            let rest = &data[start.min(data.len())..];
            let len = segments
                .get(index)
                .map_or(rest.len(), |&l| l.min(rest.len()));
            &rest[..len]
        };
        let mut seg_index = 0;
        let first = segment(0, 0);
        let mut seg_end = first.len();
        let mut mqc = MqcDecoder::new(first);
        Self::init_mqc_contexts_dec(&mut mqc);

        let mut order = std::mem::take(&mut self.order);
        self.stripe_order_into(&mut order);
        let mut passtype: u8 = 2;
        let mut bpno = numbps - 1;

        for p in 0..num_passes {
            let raw = cblksty.is_raw(p);
            match (passtype, raw) {
                (0, false) => self.dec_sigpass(&mut mqc, bpno, orient, &order),
                (0, true) => self.dec_sigpass_raw(&mut mqc, bpno, &order),
                (1, false) => self.dec_refpass(&mut mqc, bpno, &order),
                (1, true) => self.dec_refpass_raw(&mut mqc, bpno, &order),
                _ => {
                    self.dec_clnpass(&mut mqc, bpno, orient);
                    if cblksty.contains(CblkStyle::SEGSYM) {
                        for _ in 0..4 {
                            mqc.decode(T1_CTXNO_UNI);
                        }
                    }
                }
            }

            if cblksty.contains(CblkStyle::RESET) && !raw {
                Self::init_mqc_contexts_dec(&mut mqc);
            }

            if p + 1 < num_passes && cblksty.terminates_after(p) {
                seg_index += 1;
                let next = segment(seg_index, seg_end);
                seg_end += next.len();
                if cblksty.is_raw(p + 1) {
                    mqc.restart_raw(next);
                } else {
                    mqc.restart(next);
                }
            }

            passtype += 1;
            if passtype == 3 {
                passtype = 0;
                if bpno == 0 {
                    break;
                }
                bpno -= 1;
            }
        }
        self.order = order;
        if roishift > 0 {
            for d in &mut self.data {
                *d = (*d & (1 << 31)) | realign_roi(*d & 0x7FFF_FFFF, roishift);
            }
        }
        Ok(())
    }

    // ── Significance Propagation Pass (encoder) ──

    fn enc_sigpass(&mut self, mqc: &mut MqcEncoder, bpno: u32, orient: Orient) {
        for (x, y) in self.stripe_order() {
            let fi = self.fi(x, y);
            if self.flags[fi].significant || !self.has_significant_neighbor(x, y) {
                continue;
            }

            let di = self.di(x, y);
            let mag = self.data[di] & 0x7FFF_FFFF;
            let bit = (mag >> bpno) & 1;

            let ctx = self.get_zc_ctx(x, y, orient);
            mqc.encode(ctx, bit);

            if bit == 1 {
                let sign = self.data[di] >> 31;
                let (sc_ctx, spb) = self.get_sc_ctx_and_spb(x, y);
                mqc.encode(sc_ctx, sign ^ spb);
                self.update_flags(x, y, sign != 0);
            }

            self.flags[fi].visited = true;
        }
    }

    // ── Magnitude Refinement Pass (encoder) ──

    fn enc_refpass(&mut self, mqc: &mut MqcEncoder, bpno: u32) {
        for (x, y) in self.stripe_order() {
            let fi = self.fi(x, y);
            if !self.flags[fi].significant || self.flags[fi].visited {
                continue;
            }

            let di = self.di(x, y);
            let mag = self.data[di] & 0x7FFF_FFFF;
            let bit = (mag >> bpno) & 1;

            let ctx = self.get_mag_ctx(x, y);
            mqc.encode(ctx, bit);

            self.flags[fi].refined = true;
        }
    }

    // ── Cleanup Pass (encoder) ──

    fn enc_clnpass(&mut self, mqc: &mut MqcEncoder, bpno: u32, orient: Orient) {
        let w = self.w;
        let h = self.h;

        let mut y = 0u32;
        while y < h {
            let strip_h = std::cmp::min(4, h - y);

            for x in 0..w {
                if strip_h == 4 && self.run_mode_eligible(x, y) {
                    let mut first_nz = 4u32;
                    for dy in 0..4 {
                        let mag = self.data[self.di(x, y + dy)] & 0x7FFF_FFFF;
                        if (mag >> bpno) & 1 != 0 {
                            first_nz = dy;
                            break;
                        }
                    }

                    mqc.encode(T1_CTXNO_AGG, u32::from(first_nz < 4));
                    if first_nz == 4 {
                        continue;
                    }

                    mqc.encode(T1_CTXNO_UNI, (first_nz >> 1) & 1);
                    mqc.encode(T1_CTXNO_UNI, first_nz & 1);

                    let sign = self.data[self.di(x, y + first_nz)] >> 31;
                    let (sc_ctx, spb) = self.get_sc_ctx_and_spb(x, y + first_nz);
                    mqc.encode(sc_ctx, sign ^ spb);
                    self.update_flags(x, y + first_nz, sign != 0);

                    for dy in (first_nz + 1)..4 {
                        self.enc_clnpass_step(mqc, bpno, orient, x, y + dy);
                    }
                    continue;
                }

                for dy in 0..strip_h {
                    self.enc_clnpass_step(mqc, bpno, orient, x, y + dy);
                }
            }
            y += 4;
        }

        self.clear_visited();
    }

    fn run_mode_eligible(&self, x: u32, y: u32) -> bool {
        (0..4).all(|dy| {
            let f = self.flags[self.fi(x, y + dy)];
            !f.significant && !f.visited && !self.has_significant_neighbor(x, y + dy)
        })
    }

    /// Single coefficient step for cleanup pass (encoder).
    fn enc_clnpass_step(
        &mut self,
        mqc: &mut MqcEncoder,
        bpno: u32,
        orient: Orient,
        x: u32,
        y: u32,
    ) {
        let fi = self.fi(x, y);
        if self.flags[fi].significant || self.flags[fi].visited {
            return;
        }

        let di = self.di(x, y);
        let mag = self.data[di] & 0x7FFF_FFFF;
        let bit = (mag >> bpno) & 1;

        let ctx = self.get_zc_ctx(x, y, orient);
        mqc.encode(ctx, bit);

        if bit == 1 {
            let sign = self.data[di] >> 31;
            let (sc_ctx, spb) = self.get_sc_ctx_and_spb(x, y);
            mqc.encode(sc_ctx, sign ^ spb);
            self.update_flags(x, y, sign != 0);
        }
    }

    //

    fn dec_newly_significant(&mut self, mqc: &mut MqcDecoder, bpno: u32, x: u32, y: u32) {
        let (sc_ctx, spb) = self.get_sc_ctx_and_spb(x, y);
        let sign = (mqc.decode(sc_ctx) ^ spb) != 0;
        self.set_newly_significant(bpno, x, y, sign);
    }

    fn set_newly_significant(&mut self, bpno: u32, x: u32, y: u32, sign: bool) {
        let di = self.di(x, y);
        let oneplushalf = (2u32 << bpno) | (1u32 << bpno);
        self.data[di] = (u32::from(sign) << 31) | oneplushalf;
        self.update_flags(x, y, sign);
    }

    fn dec_sigpass(
        &mut self,
        mqc: &mut MqcDecoder,
        bpno: u32,
        orient: Orient,
        order: &[(u32, u32)],
    ) {
        for &(x, y) in order {
            let fi = self.fi(x, y);
            if self.flags[fi].significant || !self.has_significant_neighbor(x, y) {
                continue;
            }

            let ctx = self.get_zc_ctx(x, y, orient);
            if mqc.decode(ctx) != 0 {
                self.dec_newly_significant(mqc, bpno, x, y);
            }
            self.flags[fi].visited = true;
        }
    }

    fn dec_sigpass_raw(&mut self, mqc: &mut MqcDecoder, bpno: u32, order: &[(u32, u32)]) {
        for &(x, y) in order {
            let fi = self.fi(x, y);
            if self.flags[fi].significant || !self.has_significant_neighbor(x, y) {
                continue;
            }
            if mqc.raw_decode() != 0 {
                let sign = mqc.raw_decode() != 0;
                self.set_newly_significant(bpno, x, y, sign);
            }
            self.flags[fi].visited = true;
        }
    }

    fn dec_refpass(&mut self, mqc: &mut MqcDecoder, bpno: u32, order: &[(u32, u32)]) {
        self.refine(
            bpno,
            order,
            |t1, x, y, mqc: &mut MqcDecoder| mqc.decode(t1.get_mag_ctx(x, y)),
            mqc,
        );
    }

    fn dec_refpass_raw(&mut self, mqc: &mut MqcDecoder, bpno: u32, order: &[(u32, u32)]) {
        self.refine(
            bpno,
            order,
            |_, _, _, mqc: &mut MqcDecoder| mqc.raw_decode(),
            mqc,
        );
    }

    fn refine(
        &mut self,
        bpno: u32,
        order: &[(u32, u32)],
        bit: impl Fn(&Self, u32, u32, &mut MqcDecoder) -> u32,
        mqc: &mut MqcDecoder,
    ) {
        let half = 1u32 << bpno;
        for &(x, y) in order {
            let fi = self.fi(x, y);
            if !self.flags[fi].significant || self.flags[fi].visited {
                continue;
            }
            let b = bit(self, x, y, mqc);
            let di = self.di(x, y);
            let sign = self.data[di] & (1u32 << 31);
            let mag = self.data[di] & 0x7FFF_FFFF;
            let mag = if b != 0 { mag + half } else { mag - half };
            self.data[di] = sign | mag;
            self.flags[fi].refined = true;
        }
    }

    fn dec_clnpass(&mut self, mqc: &mut MqcDecoder, bpno: u32, orient: Orient) {
        let w = self.w;
        let h = self.h;

        let mut y = 0u32;
        while y < h {
            let strip_h = std::cmp::min(4, h - y);

            for x in 0..w {
                if strip_h == 4 && self.run_mode_eligible(x, y) {
                    if mqc.decode(T1_CTXNO_AGG) == 0 {
                        continue;
                    }
                    let run_hi = mqc.decode(T1_CTXNO_UNI);
                    let run_lo = mqc.decode(T1_CTXNO_UNI);
                    let first_nz = (run_hi << 1) | run_lo;

                    self.dec_newly_significant(mqc, bpno, x, y + first_nz);

                    for dy in (first_nz + 1)..4 {
                        self.dec_clnpass_step(mqc, bpno, orient, x, y + dy);
                    }
                    continue;
                }

                for dy in 0..strip_h {
                    self.dec_clnpass_step(mqc, bpno, orient, x, y + dy);
                }
            }
            y += 4;
        }

        self.clear_visited();
    }

    fn dec_clnpass_step(
        &mut self,
        mqc: &mut MqcDecoder,
        bpno: u32,
        orient: Orient,
        x: u32,
        y: u32,
    ) {
        let fi = self.fi(x, y);
        if self.flags[fi].significant || self.flags[fi].visited {
            return;
        }

        let ctx = self.get_zc_ctx(x, y, orient);
        if mqc.decode(ctx) != 0 {
            self.dec_newly_significant(mqc, bpno, x, y);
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
    let mag = (v & 0x7FFF_FFFF) as i32;
    if v & (1 << 31) != 0 {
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
