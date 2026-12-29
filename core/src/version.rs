/// Protocol number Pumpkin speaks natively.
pub const SERVER_PROTOCOL: u32 = 2259;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ClientVersion {
    /// 26.40 to 26.44
    V2168,
    /// 26.45
    V2169,
    /// 26.50 to 26.52
    V2193,
    /// 26.60 to 26.66
    V2225,
}

impl ClientVersion {
    pub const ALL: [Self; 4] = [Self::V2168, Self::V2169, Self::V2193, Self::V2225];

    pub fn from_protocol(protocol: u32) -> Option<Self> {
        match protocol {
            2168 => Some(Self::V2168),
            2169 => Some(Self::V2169),
            2193 => Some(Self::V2193),
            2225 => Some(Self::V2225),
            _ => None,
        }
    }

    pub const fn protocol(self) -> u32 {
        match self {
            Self::V2168 => 2168,
            Self::V2169 => 2169,
            Self::V2193 => 2193,
            Self::V2225 => 2225,
        }
    }

    /// True when the client predates the protocol that introduced a change.
    pub const fn predates(self, protocol: u32) -> bool {
        self.protocol() < protocol
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_numbers_round_trip() {
        for version in ClientVersion::ALL {
            assert_eq!(
                ClientVersion::from_protocol(version.protocol()),
                Some(version)
            );
        }
        assert_eq!(ClientVersion::from_protocol(SERVER_PROTOCOL), None);
    }
}
