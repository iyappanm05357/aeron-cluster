#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum OrderStatus {
    ACCEPTED = 0x0_u8, 
    REJECTED = 0x1_u8, 
    CANCELLED = 0x2_u8, 
    FILLED = 0x3_u8, 
    PARTIALLY_FILLED = 0x4_u8, 
    #[default]
    NullVal = 0xff_u8, 
}
impl From<u8> for OrderStatus {
    #[inline]
    fn from(v: u8) -> Self {
        match v {
            0x0_u8 => Self::ACCEPTED, 
            0x1_u8 => Self::REJECTED, 
            0x2_u8 => Self::CANCELLED, 
            0x3_u8 => Self::FILLED, 
            0x4_u8 => Self::PARTIALLY_FILLED, 
            _ => Self::NullVal,
        }
    }
}
impl From<OrderStatus> for u8 {
    #[inline]
    fn from(v: OrderStatus) -> Self {
        match v {
            OrderStatus::ACCEPTED => 0x0_u8, 
            OrderStatus::REJECTED => 0x1_u8, 
            OrderStatus::CANCELLED => 0x2_u8, 
            OrderStatus::FILLED => 0x3_u8, 
            OrderStatus::PARTIALLY_FILLED => 0x4_u8, 
            OrderStatus::NullVal => 0xff_u8,
        }
    }
}
impl core::str::FromStr for OrderStatus {
    type Err = ();

    #[inline]
    fn from_str(v: &str) -> core::result::Result<Self, Self::Err> {
        match v {
            "ACCEPTED" => Ok(Self::ACCEPTED), 
            "REJECTED" => Ok(Self::REJECTED), 
            "CANCELLED" => Ok(Self::CANCELLED), 
            "FILLED" => Ok(Self::FILLED), 
            "PARTIALLY_FILLED" => Ok(Self::PARTIALLY_FILLED), 
            _ => Ok(Self::NullVal),
        }
    }
}
impl core::fmt::Display for OrderStatus {
    #[inline]
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::ACCEPTED => write!(f, "ACCEPTED"), 
            Self::REJECTED => write!(f, "REJECTED"), 
            Self::CANCELLED => write!(f, "CANCELLED"), 
            Self::FILLED => write!(f, "FILLED"), 
            Self::PARTIALLY_FILLED => write!(f, "PARTIALLY_FILLED"), 
            Self::NullVal => write!(f, "NullVal"),
        }
    }
}
