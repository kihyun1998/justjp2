use justjp2::quantize::*;

#[test]
fn no_quantization_passthrough() {
    // With guard_bits=0, values should be unchanged
    let mut coeffs = vec![100, -200, 300, 0, -50];
    let original = coeffs.clone();
    no_quantize(&mut coeffs, 0);
    assert_eq!(coeffs, original);

    // With guard_bits=2, values should be right-shifted by 2
    let mut coeffs = vec![100, -200, 300, 0, -52];
    no_quantize(&mut coeffs, 2);
    assert_eq!(coeffs, vec![25, -50, 75, 0, -13]);
}

#[test]
fn step_size_follows_e3() {
    let ss = StepSize {
        exponent: 10,
        mantissa: 512,
    };
    assert_eq!(ss.delta(8), 0.3125);
    assert_eq!(ss.delta(9), 0.625);
    assert_eq!(ss.delta(10), 1.25);
    let ss = StepSize {
        exponent: 0,
        mantissa: 2047,
    };
    assert_eq!(ss.delta(1), 2.0 * (1.0 + 2047.0 / 2048.0));
}

#[test]
fn derived_step_sizes_follow_e5() {
    let ll = StepSize {
        exponent: 10,
        mantissa: 100,
    };
    let steps = derive_step_sizes(ll, 3).unwrap();
    let exponents: Vec<u8> = steps.iter().map(|s| s.exponent).collect();
    assert_eq!(exponents, [10, 10, 10, 10, 9, 9, 9, 8, 8, 8]);
    assert!(steps.iter().all(|s| s.mantissa == 100));

    assert_eq!(derive_step_sizes(ll, 0).unwrap(), [ll]);
}

#[test]
fn derived_exponent_below_zero_is_refused() {
    let ll = StepSize {
        exponent: 1,
        mantissa: 0,
    };
    assert!(derive_step_sizes(ll, 2).is_some());
    assert!(derive_step_sizes(ll, 3).is_none());
}

#[test]
fn dequantization_follows_e6_with_half_reconstruction() {
    let doubled = [0, 3, -3, 13, 12, -14, 6];
    let mut out = [f64::NAN; 7];
    dequantize_band(&doubled, 0.5, &mut out);
    assert_eq!(out, [0.0, 0.75, -0.75, 3.25, 3.0, -3.5, 1.5]);
}

#[test]
fn stepsize_encode_decode() {
    // Test various exponent/mantissa combinations
    let test_cases = [
        (0u8, 0u16),
        (31, 2047), // max values
        (15, 1024),
        (8, 256),
        (1, 1),
    ];

    for (exp, mant) in &test_cases {
        let ss = StepSize {
            exponent: *exp,
            mantissa: *mant,
        };
        let encoded = ss.to_u16();
        let decoded = StepSize::from_u16(encoded);
        assert_eq!(
            ss, decoded,
            "Roundtrip failed for exponent={}, mantissa={}",
            exp, mant
        );
    }
}

#[test]
fn guard_bits_effect() {
    let mut coeffs_g0 = vec![1024, -512, 256];
    let mut coeffs_g2 = vec![1024, -512, 256];

    let ss = StepSize {
        exponent: 10,
        mantissa: 0,
    };

    quantize_band(&mut coeffs_g0, &ss, 0);
    quantize_band(&mut coeffs_g2, &ss, 2);

    // With more guard bits, the effective step size is smaller (exponent - guard_bits),
    // so quantized values should be larger (less division).
    // guard_bits=0: step = 2^10 = 1024, so 1024/1024 = 1
    // guard_bits=2: step = 2^8 = 256, so 1024/256 = 4
    assert_eq!(coeffs_g0[0], 1);
    assert_eq!(coeffs_g2[0], 4);
}

#[test]
fn zero_coefficient() {
    let mut coeffs = vec![0];
    let ss = StepSize {
        exponent: 10,
        mantissa: 512,
    };

    // Forward quantization
    quantize_band(&mut coeffs, &ss, 2);
    assert_eq!(coeffs[0], 0);

    // No quantization
    no_quantize(&mut coeffs, 3);
    assert_eq!(coeffs[0], 0);
}
