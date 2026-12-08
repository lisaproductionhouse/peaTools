//! Tài khoản, số dư (Gold / Xu) và phiên đăng nhập.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wallet {
    pub gold: u64,
    pub xu: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub email: String,
    pub wallet: Wallet,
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
