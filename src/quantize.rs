//! Phase 6: Quantization
//!
//! Implements JPEG 2000 scalar quantization as specified in ITU-T T.800.
//! Provides step size encoding/decoding and forward/inverse quantization.

use crate::t1::Orient;

/// Quantization step size (exponent + mantissa representation)
/// As stored in QCD/QCC marker segments.
/// The step it gives a sub-band is [`StepSize::delta`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepSize {
    /// 5-bit exponent
    pub exponent: u8,
    /// 11-bit mantissa
    pub mantissa: u16,
}

impl StepSize {
    /// Pack into 16-bit value: [exponent(5) | mantissa(11)]
    pub fn to_u16(&self) -> u16 {
        ((self.exponent as u16) << 11) | (self.mantissa & 0x7FF)
    }

    /// Unpack from 16-bit value
    pub fn from_u16(val: u16) -> Self {
        StepSize {
            exponent: (val >> 11) as u8,
            mantissa: val & 0x7FF,
        }
    }

    /// The quantization step Δb of a sub-band whose nominal dynamic range is
    /// `rb` bits, Rb = RI + log2(gain_b) (T.800 Equations E-3 and E-4):
    /// `2^(Rb − εb) · (1 + μb / 2^11)`.
    pub fn delta(&self, rb: u32) -> f64 {
        let base = 1.0 + f64::from(self.mantissa) / 2048.0;
        base * 2.0_f64.powi(rb as i32 - i32::from(self.exponent))
    }
}

/// The nominal dynamic range Rb, in bits, of a sub-band of a component with
/// `precision` bits (T.800 Equation E-4 and Table E.1): the precision plus
/// log2 of the sub-band's gain, 0 for LL, 1 for HL and LH, 2 for HH.
pub fn nominal_range(precision: u32, orient: Orient) -> u32 {
    precision
        + match orient {
            Orient::LL => 0,
            Orient::HL | Orient::LH => 1,
            Orient::HH => 2,
        }
}

/// The step sizes of every sub-band under derived quantization (T.800
/// Equation E-5), in QCD order, from the one signalled for the NL·LL band:
/// a band `nb` levels from the tile-component keeps the mantissa and has the
/// exponent `εo − NL + nb`.
///
/// Returns `None` when an exponent would fall below 0.
pub fn derive_step_sizes(ll: StepSize, num_decomp: u32) -> Option<Vec<StepSize>> {
    let mut steps = Vec::with_capacity(1 + 3 * num_decomp as usize);
    steps.push(ll);
    for level in 0..num_decomp {
        let exponent = u32::from(ll.exponent).checked_sub(level)?;
        let step = StepSize {
            exponent: exponent as u8,
            mantissa: ll.mantissa,
        };
        steps.extend([step; 3]);
    }
    Some(steps)
}

// ---------------------------------------------------------------------------
// Quantization / dequantization
// ---------------------------------------------------------------------------

/// Forward scalar quantization: coeff -> quantized index.
/// q = sign(c) * floor(|c| / step)
///
/// The effective step size is computed from the StepSize and guard_bits as:
///   step = (1 + mantissa/2048) * 2^(exponent - guard_bits)
/// but we work in fixed-point to avoid floating-point issues.
pub fn quantize_band(coeffs: &mut [i32], stepsize: &StepSize, guard_bits: u8) {
    // Effective step = (1 + mantissa/2048) * 2^(exponent - guard_bits)
    // We compute in floating point for simplicity.
    let exp_val = stepsize.exponent as i32 - guard_bits as i32;
    let step = (1.0 + stepsize.mantissa as f64 / 2048.0) * 2.0_f64.powi(exp_val);

    if step <= 0.0 {
        return;
    }

    for c in coeffs.iter_mut() {
        if *c == 0 {
            continue;
        }
        let sign = if *c < 0 { -1 } else { 1 };
        let abs_val = (*c as f64).abs();
        *c = sign * (abs_val / step).floor() as i32;
    }
}

/// Reconstruct the transform coefficients of an irreversible sub-band whose
/// step is `delta` (T.800 Equation E-6 with r = 1/2), from `doubled`, each
/// coefficient as [`crate::t1::T1::decode_cblk_doubled`] leaves it: twice
/// the reconstruction in units of the step. Writes `out[i] = doubled[i] · Δb / 2`.
pub fn dequantize_band(doubled: &[i32], delta: f64, out: &mut [f64]) {
    let half_step = delta / 2.0;
    for (o, &d) in out.iter_mut().zip(doubled) {
        *o = f64::from(d) * half_step;
    }
}

/// No quantization passthrough (QNTSTY_NOQNT): just applies guard bit shift.
/// For the reversible 5/3 transform with no quantization, coefficients are
/// simply shifted by guard_bits to preserve dynamic range.
pub fn no_quantize(coeffs: &mut [i32], guard_bits: u8) {
    if guard_bits == 0 {
        return;
    }
    let shift = guard_bits as u32;
    for c in coeffs.iter_mut() {
        *c >>= shift;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stepsize_roundtrip() {
        let ss = StepSize {
            exponent: 13,
            mantissa: 1024,
        };
        let encoded = ss.to_u16();
        let decoded = StepSize::from_u16(encoded);
        assert_eq!(ss, decoded);
    }

    #[test]
    fn quantize_zero() {
        let mut coeffs = vec![0, 0, 0];
        let ss = StepSize {
            exponent: 10,
            mantissa: 0,
        };
        quantize_band(&mut coeffs, &ss, 2);
        assert_eq!(coeffs, vec![0, 0, 0]);
    }
}
