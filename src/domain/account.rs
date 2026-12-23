//! Tài khoản, số dư (Gold / Xu) và phiên đăng nhập.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wallet {
    pub gold: u64,
    pub xu: u64,
}

/// Thời điểm Xu hết hạn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XuExpiry {
    Never,
    /// Server thật sẽ trả ngày hết hạn; mock luôn là `Never`.
    #[allow(dead_code)]
    On {
        year: u16,
        month: u8,
        day: u8,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub email: String,
    pub wallet: Wallet,
    pub xu_expiry: XuExpiry,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Session {
    SignedIn(Account),
    SignedOut,
}

impl Session {
    pub fn account(&self) -> Option<&Account> {
        match self {
            Session::SignedIn(account) => Some(account),
            Session::SignedOut => None,
        }
    }

    pub fn is_signed_in(&self) -> bool {
        matches!(self, Session::SignedIn(_))
    }
}
