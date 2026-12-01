//! Application users who log in to the UI.

use serde::{Deserialize, Serialize};

/// What a user may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UserRole {
    /// Full access, including users and provider credentials.
    Admin,
    /// Only what their grants allow.
    User,
}

impl UserRole {
    /// The value stored in the `users.role` column.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::User => "user",
        }
    }

    /// Parse a stored role; unknown values fall back to the least privilege.
    #[must_use]
    pub fn from_db(value: &str) -> Self {
        match value {
            "admin" => Self::Admin,
            _ => Self::User,
        }
    }
}

/// A user row. `password_hash` is an argon2 PHC string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    /// Primary key (UUID string).
    pub id: String,
    /// Login name, unique.
    pub username: String,
    /// argon2 hash of the password.
    pub password_hash: String,
    /// Access level.
    pub role: UserRole,
    /// The user must set a new password before the API opens; the seeded
    /// default admin starts this way.
    pub must_change_password: bool,
    /// Creation time (epoch millis).
    pub created_at: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_role_falls_back_to_user() {
        assert_eq!(UserRole::from_db("root"), UserRole::User);
        assert_eq!(UserRole::from_db("viewer"), UserRole::User);
        assert_eq!(UserRole::from_db("admin"), UserRole::Admin);
    }
}
