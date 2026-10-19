//! The authenticated caller, built from a verified JWT.

/// `memberId` is absent on service tokens (for example the lobby's `WORDONLINE_SERVER` token).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrincipalDetails {
    pub member_id: Option<i64>,
    pub authorities: Vec<String>,
}

impl PrincipalDetails {
    pub fn new(member_id: Option<i64>, authorities: Vec<String>) -> PrincipalDetails {
        PrincipalDetails {
            member_id,
            authorities,
        }
    }

    pub fn get_uid(&self) -> Option<i64> {
        self.member_id
    }

    /// `"user" + memberId`; Java prints a missing id as `null`.
    pub fn get_username(&self) -> String {
        match self.member_id {
            Some(id) => format!("user{id}"),
            None => "usernull".to_string(),
        }
    }

    pub fn has_authority(&self, authority: &str) -> bool {
        self.authorities.iter().any(|value| value == authority)
    }

    pub fn has_any_authority(&self, authorities: &[&str]) -> bool {
        authorities
            .iter()
            .any(|authority| self.has_authority(authority))
    }
}
