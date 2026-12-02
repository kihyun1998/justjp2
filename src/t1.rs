//! Tier-1 EBCOT block coder (ITU-T T.800 Annex D)
//!
//! Per-pixel flag-based implementation for clarity.
//! Implements significance propagation, magnitude refinement, and cleanup passes
//! using MQ arithmetic coding, each pass in the stripe scan of Annex D.1.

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
        /// BYPASS (LAZY): use raw coding for sig/ref passes after 4th bitplane
        const BYPASS  = 0x01;
        /// RESET: reset MQC contexts after each pass
        const RESET   = 0x02;
        /// TERMALL: terminate all passes (flush after every pass)
        const TERMALL = 0x04;
        /// VSC: vertical stripe causal context (not implemented yet)
        const VSC     = 0x08;
        /// PTERM: predictable termination
        const PTERM   = 0x10;
        /// SEGSYM: segmentation symbols
        const SEGSYM  = 0x20;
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
}

impl T1 {
    pub fn new(w: u32, h: u32) -> Self {
        let stride = (w + 2) as usize;
        let flag_count = stride * (h + 2) as usize;
        Self {
            w,
            h,
            data: vec![0u32; (w * h) as usize],
            flags: vec![CoeffFlags::default(); flag_count],
            flags_stride: stride,
        }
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
        self.data
            .iter()
            .map(|&v| {
                let mag = (v & 0x7FFF_FFFF) as i32;
                if v & (1 << 31) != 0 {
                    -mag
                } else {
                    mag
                }
            })
            .collect()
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

    /// Returns whether any of the 8 neighbors is significant.
    fn has_significant_neighbor(&self, x: u32, y: u32) -> bool {
        let fi = self.fi(x, y);
        let s = self.flags_stride;
        self.flags[fi - s - 1].significant
            || self.flags[fi - s].significant
            || self.flags[fi - s + 1].significant
            || self.flags[fi - 1].significant
            || self.flags[fi + 1].significant
            || self.flags[fi + s - 1].significant
            || self.flags[fi + s].significant
            || self.flags[fi + s + 1].significant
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

        let sig_n = self.flags[fi - s].significant as u32;
        let sig_s = self.flags[fi + s].significant as u32;
        let sig_w = self.flags[fi - 1].significant as u32;
        let sig_e = self.flags[fi + 1].significant as u32;
        let sum_d = self.flags[fi - s - 1].significant as u32
            + self.flags[fi - s + 1].significant as u32
            + self.flags[fi + s - 1].significant as u32
            + self.flags[fi + s + 1].significant as u32;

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

        let contrib = |f: &CoeffFlags| -> i32 {
            if !f.significant {
                0
            } else if f.sign {
                -1
            } else {
                1
            }
        };

        let h = (contrib(&self.flags[fi - 1]) + contrib(&self.flags[fi + 1])).signum();
        let v = (contrib(&self.flags[fi - s]) + contrib(&self.flags[fi + s])).signum();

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
        let mut order = Vec::with_capacity((self.w * self.h) as usize);
        for y0 in (0..self.h).step_by(4) {
            let y1 = (y0 + 4).min(self.h);
            for x in 0..self.w {
                for y in y0..y1 {
                    order.push((x, y));
                }
            }
        }
        order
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

        let termall = cblksty.contains(CblkStyle::TERMALL);
        let reset = cblksty.contains(CblkStyle::RESET);

        // When TERMALL: each pass gets its own MQC segment, concatenated.
        // Otherwise: single MQC stream for all passes.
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

            // TERMALL: flush after every pass (including last)
            if termall {
                mqc.flush();
                all_bytes.extend_from_slice(&mqc.to_vec());
                passes.push(CblkPass {
                    rate: all_bytes.len(),
                    pass_type: passtype,
                });
                if !is_last_pass {
                    mqc = MqcEncoder::new();
                    Self::init_mqc_contexts_enc(&mut mqc);
                }
            } else {
                passes.push(CblkPass {
                    rate: 0, // filled after final flush
                    pass_type: passtype,
                });
            }

            // RESET: reset contexts after each pass
            if reset && !termall {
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
    /// `roishift` — ROI bit shift (usually 0)
    /// `numbps` — number of bit-planes coded for this block (Mb minus the zero bit-planes)
    /// `cblksty` — code-block style flags (BYPASS, RESET, TERMALL, etc.)
    /// `pass_rates` — per-pass cumulative byte offsets (required for TERMALL; ignored otherwise)
    ///
    /// The decoded values follow T.800 E.1.2.2 with r = 1/2: a coefficient
    /// whose every bit-plane was decoded is exact, and one whose lowest decoded
    /// bit-plane is `b > 0` is reconstructed half-way into the interval left
    /// open below it.
    ///
    /// # Errors
    /// `InvalidData` when `numbps + roishift` exceeds [`MAX_BITPLANES`], the most a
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
        pass_rates: &[usize],
    ) -> Result<()> {
        self.decode_cblk_doubled(
            data, num_passes, orient, roishift, numbps, cblksty, pass_rates,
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
        pass_rates: &[usize],
    ) -> Result<()> {
        self.reset_flags();
        for d in &mut self.data {
            *d = 0;
        }
        if num_passes == 0 || numbps == 0 {
            return Ok(());
        }
        if numbps.saturating_add(roishift) > MAX_BITPLANES {
            return Err(Jp2Error::InvalidData(format!(
                "code-block has {} bit-planes, more than {MAX_BITPLANES}",
                numbps.saturating_add(roishift)
            )));
        }

        let termall = cblksty.contains(CblkStyle::TERMALL);
        let reset = cblksty.contains(CblkStyle::RESET);

        // For TERMALL, each pass is a separate segment.
        // pass_rates[i] = cumulative end offset for pass i.
        let segment = |start: usize, end: usize| -> &[u8] {
            let end = end.min(data.len());
            &data[start.min(end)..end]
        };
        let mut seg_start = 0usize;

        let mut mqc = if termall && !pass_rates.is_empty() {
            let seg_end = pass_rates[0];
            let d = MqcDecoder::new(segment(0, seg_end));
            seg_start = seg_end;
            d
        } else {
            MqcDecoder::new(data)
        };
        Self::init_mqc_contexts_dec(&mut mqc);

        let order = self.stripe_order();
        let mut passtype: u8 = 2;
        let mut bpno = roishift + numbps - 1;

        for p in 0..num_passes {
            match passtype {
                0 => self.dec_sigpass(&mut mqc, bpno, orient, &order),
                1 => self.dec_refpass(&mut mqc, bpno, &order),
                2 => self.dec_clnpass(&mut mqc, bpno, orient),
                _ => unreachable!(),
            }

            // TERMALL: init new decoder for next segment
            if termall {
                let next_pass = (p + 1) as usize;
                if next_pass < num_passes as usize && next_pass < pass_rates.len() {
                    let seg_end = pass_rates[next_pass];
                    mqc = MqcDecoder::new(segment(seg_start, seg_end));
                    Self::init_mqc_contexts_dec(&mut mqc);
                    seg_start = seg_end;
                }
            }

            // RESET: reset contexts after each pass
            if reset && !termall {
                Self::init_mqc_contexts_dec(&mut mqc);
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

    fn dec_refpass(&mut self, mqc: &mut MqcDecoder, bpno: u32, order: &[(u32, u32)]) {
        let half = 1u32 << bpno;
        for &(x, y) in order {
            let fi = self.fi(x, y);
            if !self.flags[fi].significant || self.flags[fi].visited {
                continue;
            }

            let ctx = self.get_mag_ctx(x, y);
            let bit = mqc.decode(ctx);

            let di = self.di(x, y);
            let sign = self.data[di] & (1u32 << 31);
            let mag = self.data[di] & 0x7FFF_FFFF;
            let mag = if bit != 0 { mag + half } else { mag - half };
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
        let order = t.stripe_order();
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
