//! Writing and reading the audit trail.

use domain::{AuditEntry, AuditOutcome, AuditQuery, Result};
use sea_orm::sea_query::extension::postgres::PgExpr;
use sea_orm::sea_query::Expr;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
    Set,
};

use crate::entity::audit_log;
use crate::{db_err, Store};

/// Longest text kept in a free-form column; user agents and error messages
/// can be long.
const MAX_TEXT: usize = 512;

fn clip(value: Option<String>) -> Option<String> {
    value.map(|v| {
        if v.chars().count() <= MAX_TEXT {
            v
        } else {
            v.chars().take(MAX_TEXT).collect()
        }
    })
}

/// `%` and `_` in the search text match themselves. Backslash is
/// Postgres's default LIKE escape, so no `ESCAPE` clause is needed.
fn like_pattern(text: &str) -> String {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

impl Store {
    /// Append an entry.
    ///
    /// # Errors
    ///
    /// Returns [`domain::Error::Storage`] on a database failure.
    pub async fn record_audit(&self, e: AuditEntry) -> Result<()> {
        audit_log::ActiveModel {
            id: Set(e.id),
            created_at: Set(e.at),
            user_id: Set(e.user_id),
            username: Set(clip(e.username)),
            action: Set(e.action),
            outcome: Set(e.outcome.as_str().to_owned()),
            status: Set(i32::from(e.status)),
            method: Set(e.method),
            path: Set(clip(Some(e.path)).unwrap_or_default()),
            provider_id: Set(e.provider_id),
            provider_name: Set(e.provider_name),
            registry_id: Set(e.registry_id),
            target: Set(clip(e.target)),
            detail: Set(e.detail),
            error: Set(clip(e.error)),
            ip: Set(clip(e.ip)),
            user_agent: Set(clip(e.user_agent)),
        }
        .insert(&self.db)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    /// Entries matching `q`, newest first, at most `q.limit`.
    ///
    /// # Errors
    ///
    /// Returns [`domain::Error::Storage`] on a database failure.
    pub async fn list_audit(&self, q: &AuditQuery) -> Result<Vec<AuditEntry>> {
        use audit_log::Column as C;
        let mut cond = Condition::all();
        if let Some((at, id)) = &q.before {
            cond = cond.add(
                Condition::any().add(C::CreatedAt.lt(*at)).add(
                    Condition::all()
                        .add(C::CreatedAt.eq(*at))
                        .add(C::Id.lt(id.as_str())),
                ),
            );
        }
        if let Some(name) = &q.username {
            cond = cond.add(C::Username.eq(name.as_str()));
        }
        if let Some(action) = &q.action {
            cond = cond.add(if action.ends_with('.') {
                C::Action.starts_with(action.as_str())
            } else {
                C::Action.eq(action.as_str())
            });
        }
        if let Some(outcome) = q.outcome {
            cond = cond.add(C::Outcome.eq(outcome.as_str()));
        }
        if let Some(pid) = &q.provider_id {
            cond = cond.add(C::ProviderId.eq(pid.as_str()));
        }
        if let Some(from) = q.from {
            cond = cond.add(C::CreatedAt.gte(from));
        }
        if let Some(to) = q.to {
            cond = cond.add(C::CreatedAt.lt(to));
        }
        if let Some(text) = q.text.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            let mut any = Condition::any();
            for col in [C::Username, C::Action, C::ProviderName, C::Target, C::Ip] {
                any = any.add(Expr::col(col).ilike(like_pattern(text)));
            }
            cond = cond.add(any);
        }
        let rows = audit_log::Entity::find()
            .filter(cond)
            .order_by_desc(C::CreatedAt)
            .order_by_desc(C::Id)
            .limit(q.limit)
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows.into_iter().map(entry_from).collect())
    }

    /// Delete entries older than `before` (epoch millis). Returns how many.
    ///
    /// # Errors
    ///
    /// Returns [`domain::Error::Storage`] on a database failure.
    pub async fn prune_audit(&self, before: i64) -> Result<u64> {
        audit_log::Entity::delete_many()
            .filter(audit_log::Column::CreatedAt.lt(before))
            .exec(&self.db)
            .await
            .map(|r| r.rows_affected)
            .map_err(db_err)
    }
}

fn entry_from(m: audit_log::Model) -> AuditEntry {
    AuditEntry {
        id: m.id,
        at: m.created_at,
        user_id: m.user_id,
        username: m.username,
        action: m.action,
        outcome: AuditOutcome::parse(&m.outcome).unwrap_or(AuditOutcome::Failure),
        status: u16::try_from(m.status).unwrap_or_default(),
        method: m.method,
        path: m.path,
        provider_id: m.provider_id,
        provider_name: m.provider_name,
        registry_id: m.registry_id,
        target: m.target,
        detail: m.detail,
        error: m.error,
        ip: m.ip,
        user_agent: m.user_agent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_is_clipped_on_a_char_boundary() {
        let long = "é".repeat(MAX_TEXT + 10);
        assert_eq!(clip(Some(long)).map(|v| v.chars().count()), Some(MAX_TEXT));
        assert_eq!(clip(Some("ok".into())).as_deref(), Some("ok"));
    }

    #[test]
    fn search_wildcards_are_escaped() {
        assert_eq!(like_pattern(r"50%_a\b"), r"%50\%\_a\\b%");
    }
}
