//! Constants and small types shared across the codec.

/// The most resolution levels a tile-component has.
pub const J2K_MAXRLVLS: u32 = 33;

/// The most sub-bands a tile-component has.
pub const J2K_MAXBANDS: u32 = 3 * J2K_MAXRLVLS - 2;

/// The largest code-block edge, in samples.
pub const J2K_MAX_CBLK_SIZE: u32 = 64;

/// The number of MQ coder contexts the block coder uses.
pub const MQC_NUMCTXS: usize = 19;

/// A progression order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ProgOrder {
    /// Layer-Resolution-Component-Precinct
    Lrcp = 0,
    /// Resolution-Layer-Component-Precinct
    Rlcp = 1,
    /// Resolution-Precinct-Component-Layer
    Rpcl = 2,
    /// Precinct-Component-Resolution-Layer
    Pcrl = 3,
    /// Component-Precinct-Resolution-Layer
    Cprl = 4,
}

impl ProgOrder {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Lrcp),
            1 => Some(Self::Rlcp),
            2 => Some(Self::Rpcl),
            3 => Some(Self::Pcrl),
            4 => Some(Self::Cprl),
            _ => None,
        }
    }
}

/// A colour space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum ColorSpace {
    #[default]
    Unknown = 0,
    Unspecified = 1,
    /// sRGB
    Srgb = 2,
    /// Grayscale
    Gray = 3,
    /// YCbCr (YUV)
    Ycc = 4,
    /// CMYK
    Cmyk = 5,
    /// e-YCC
    Eycc = 6,
}

/// A codestream or a JP2 file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum CodecFormat {
    /// Raw J2K codestream
    J2k = 0,
    /// A JP2 file.
    Jp2 = 1,
}

/// A quantization style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum QuantStyle {
    /// No quantization
    None = 0,
    /// Scalar implicit (derived)
    ScalarImplicit = 1,
    /// Scalar explicit
    ScalarExplicit = 2,
}
