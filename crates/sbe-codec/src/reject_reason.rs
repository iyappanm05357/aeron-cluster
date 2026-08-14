#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum RejectReason {
    NONE = 0x0_u8, 
    UNKNOWN_ORDER = 0x1_u8, 
    DUPLICATE_ORDER_ID = 0x2_u8, 
    INVALID_QUANTITY = 0x3_u8, 
    INVALID_PRICE = 0x4_u8, 
    SELF_TRADE = 0x5_u8, 
    #[default]
    NullVal = 0xff_u8, 
}
impl From<u8> for RejectReason {
    #[inline]
    fn from(v: u8) -> Self {
        match v {
            0x0_u8 => Self::NONE, 
            0x1_u8 => Self::UNKNOWN_ORDER, 
            0x2_u8 => Self::DUPLICATE_ORDER_ID, 
            0x3_u8 => Self::INVALID_QUANTITY, 
            0x4_u8 => Self::INVALID_PRICE, 
            0x5_u8 => Self::SELF_TRADE, 
            _ => Self::NullVal,
        }
    }
}
impl From<RejectReason> for u8 {
    #[inline]
    fn from(v: RejectReason) -> Self {
        match v {
            RejectReason::NONE => 0x0_u8, 
            RejectReason::UNKNOWN_ORDER => 0x1_u8, 
            RejectReason::DUPLICATE_ORDER_ID => 0x2_u8, 
            RejectReason::INVALID_QUANTITY => 0x3_u8, 
            RejectReason::INVALID_PRICE => 0x4_u8, 
            RejectReason::SELF_TRADE => 0x5_u8, 
            RejectReason::NullVal => 0xff_u8,
        }
    }
}
impl core::str::FromStr for RejectReason {
    type Err = ();

    #[inline]
    fn from_str(v: &str) -> core::result::Result<Self, Self::Err> {
        match v {
            "NONE" => Ok(Self::NONE), 
            "UNKNOWN_ORDER" => Ok(Self::UNKNOWN_ORDER), 
            "DUPLICATE_ORDER_ID" => Ok(Self::DUPLICATE_ORDER_ID), 
            "INVALID_QUANTITY" => Ok(Self::INVALID_QUANTITY), 
            "INVALID_PRICE" => Ok(Self::INVALID_PRICE), 
            "SELF_TRADE" => Ok(Self::SELF_TRADE), 
            _ => Ok(Self::NullVal),
        }
    }
}
impl core::fmt::Display for RejectReason {
    #[inline]
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NONE => write!(f, "NONE"), 
            Self::UNKNOWN_ORDER => write!(f, "UNKNOWN_ORDER"), 
            Self::DUPLICATE_ORDER_ID => write!(f, "DUPLICATE_ORDER_ID"), 
            Self::INVALID_QUANTITY => write!(f, "INVALID_QUANTITY"), 
            Self::INVALID_PRICE => write!(f, "INVALID_PRICE"), 
            Self::SELF_TRADE => write!(f, "SELF_TRADE"), 
            Self::NullVal => write!(f, "NullVal"),
        }
    }
}
