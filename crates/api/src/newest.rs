//! Newest-first listings of repositories and artifacts.
//!
//! Providers page in their own order: Vultr lists repositories by name, and
//! Docker Hub's tag order is close to, but not quite, newest first. Neither
//! takes a sort parameter, so the server reads every page, sorts, and pages
//! the result itself. Past [`SORT_LIMIT`] items that costs too many provider
//! calls per page view, and the listing falls back to the provider's pages,
//! each sorted on its own.

use std::future::Future;

use chrono::DateTime;
use registry::{Artifact, Page, Paged, RegistryResult};

/// Most items read to sort one listing.
pub(crate) const SORT_LIMIT: usize = 1000;
/// Page size used while reading everything.
const READ_PAGE: u32 = 100;
/// Page size when the caller names none.
const DEFAULT_PAGE: u32 = 50;
/// Cursor prefix for an offset into the sorted listing.
const OFFSET: &str = "o:";
/// Cursor prefix for a provider cursor, used past [`SORT_LIMIT`].
const PROVIDER: &str = "p:";

/// Epoch milliseconds of an RFC 3339 time; `None` sorts last.
pub(crate) fn millis(time: Option<&str>) -> Option<i64> {
    time.and_then(|t| DateTime::parse_from_rfc3339(t).ok())
        .map(|t| t.timestamp_millis())
}

/// Stable sort, newest first, undated items last in provider order.
fn sort_newest<T>(items: &mut [T], time: &impl Fn(&T) -> Option<i64>) {
    items.sort_by_key(|item| std::cmp::Reverse(time(item).unwrap_or(i64::MIN)));
}

/// Page `page` of `fetch`'s items, newest first by `time`. `merge` runs on
/// the whole list before sorting, so items split across provider pages can
/// be joined.
///
/// # Errors
///
/// Returns the provider's error.
pub(crate) async fn list<T, F, Fut>(
    page: &Page,
    mut fetch: F,
    time: impl Fn(&T) -> Option<i64>,
    merge: impl FnOnce(&mut Vec<T>),
) -> RegistryResult<Paged<T>>
where
    F: FnMut(Page) -> Fut,
    Fut: Future<Output = RegistryResult<Paged<T>>>,
{
    let per_page = page.per_page.unwrap_or(DEFAULT_PAGE).clamp(1, READ_PAGE);
    let cursor = page.cursor.as_deref().filter(|c| !c.is_empty());
    if let Some(provider_cursor) = cursor.and_then(|c| c.strip_prefix(PROVIDER)) {
        let got = fetch(Page {
            per_page: Some(per_page),
            cursor: Some(provider_cursor.to_owned()),
        })
        .await?;
        return Ok(provider_page(got, &time));
    }
    let offset = cursor
        .and_then(|c| c.strip_prefix(OFFSET))
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(0);

    let mut all: Vec<T> = Vec::new();
    let mut next: Option<String> = None;
    loop {
        let got = fetch(Page {
            per_page: Some(READ_PAGE),
            cursor: next.take(),
        })
        .await?;
        let too_many = got.total.is_some_and(|t| t > SORT_LIMIT as u64)
            || all.len() + got.items.len() > SORT_LIMIT;
        if too_many {
            let first = fetch(Page {
                per_page: Some(per_page),
                cursor: None,
            })
            .await?;
            return Ok(provider_page(first, &time));
        }
        all.extend(got.items);
        match got.next_cursor {
            Some(c) if !c.is_empty() => next = Some(c),
            _ => break,
        }
    }
    merge(&mut all);
    sort_newest(&mut all, &time);
    Ok(offset_page(all, offset, per_page as usize))
}

/// One provider page, sorted within itself, with its cursors marked.
fn provider_page<T>(mut got: Paged<T>, time: &impl Fn(&T) -> Option<i64>) -> Paged<T> {
    sort_newest(&mut got.items, time);
    let mark = |c: Option<String>| {
        c.filter(|c| !c.is_empty())
            .map(|c| format!("{PROVIDER}{c}"))
    };
    Paged {
        items: got.items,
        total: got.total,
        next_cursor: mark(got.next_cursor),
        prev_cursor: mark(got.prev_cursor),
    }
}

fn offset_page<T>(all: Vec<T>, offset: usize, per_page: usize) -> Paged<T> {
    let total = all.len();
    let offset = offset.min(total);
    let end = offset.saturating_add(per_page);
    Paged {
        items: all.into_iter().skip(offset).take(per_page).collect(),
        total: Some(total as u64),
        next_cursor: (end < total).then(|| format!("{OFFSET}{end}")),
        prev_cursor: (offset > 0).then(|| format!("{OFFSET}{}", offset.saturating_sub(per_page))),
    }
}

/// Join artifacts that share a digest. Docker Hub lists tags, and two tags on
/// one digest can land on different pages.
pub(crate) fn merge_artifacts(items: &mut Vec<Artifact>) {
    let mut out: Vec<Artifact> = Vec::with_capacity(items.len());
    for a in items.drain(..) {
        if let Some(seen) = out.iter_mut().find(|o| o.digest == a.digest) {
            seen.tags.extend(a.tags);
            if millis(a.pushed_at.as_deref()) > millis(seen.pushed_at.as_deref()) {
                seen.pushed_at = a.pushed_at;
            }
            if millis(a.pulled_at.as_deref()) > millis(seen.pulled_at.as_deref()) {
                seen.pulled_at = a.pulled_at;
            }
        } else {
            out.push(a);
        }
    }
    *items = out;
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests may unwrap")]
mod tests {
    use super::*;
    use registry::Tag;

    /// A provider holding `n` items dated by index, in name order (oldest
    /// first), paged `per_page` at a time with numeric cursors.
    fn provider(
        n: usize,
    ) -> impl FnMut(Page) -> std::future::Ready<RegistryResult<Paged<(String, i64)>>> {
        move |p: Page| {
            let size = p.per_page.unwrap_or(10) as usize;
            let start: usize = p.cursor.as_deref().map_or(0, |c| c.parse().unwrap());
            let items: Vec<_> = (start..n.min(start + size))
                .map(|i| (format!("item-{i:04}"), i as i64))
                .collect();
            std::future::ready(Ok(Paged {
                items,
                total: Some(n as u64),
                next_cursor: (start + size < n).then(|| (start + size).to_string()),
                prev_cursor: None,
            }))
        }
    }

    fn names(p: &Paged<(String, i64)>) -> Vec<&str> {
        p.items.iter().map(|i| i.0.as_str()).collect()
    }

    #[tokio::test]
    async fn sorts_across_provider_pages_and_pages_by_offset() {
        let page = Page {
            per_page: Some(2),
            cursor: None,
        };
        let first = list(&page, provider(250), |i| Some(i.1), |_| {})
            .await
            .unwrap();
        assert_eq!(names(&first), ["item-0249", "item-0248"]);
        assert_eq!(first.total, Some(250));
        assert_eq!(first.next_cursor.as_deref(), Some("o:2"));
        assert_eq!(first.prev_cursor, None);

        let last = Page {
            per_page: Some(2),
            cursor: Some("o:248".into()),
        };
        let last = list(&last, provider(250), |i| Some(i.1), |_| {})
            .await
            .unwrap();
        assert_eq!(names(&last), ["item-0001", "item-0000"]);
        assert_eq!(last.next_cursor, None);
        assert_eq!(last.prev_cursor.as_deref(), Some("o:246"));
    }

    #[tokio::test]
    async fn past_the_limit_it_keeps_the_provider_pages() {
        let page = Page {
            per_page: Some(3),
            cursor: None,
        };
        let first = list(&page, provider(SORT_LIMIT + 1), |i| Some(i.1), |_| {})
            .await
            .unwrap();
        assert_eq!(names(&first), ["item-0002", "item-0001", "item-0000"]);
        assert_eq!(first.next_cursor.as_deref(), Some("p:3"));

        let second = Page {
            per_page: Some(3),
            cursor: first.next_cursor,
        };
        let second = list(&second, provider(SORT_LIMIT + 1), |i| Some(i.1), |_| {})
            .await
            .unwrap();
        assert_eq!(names(&second), ["item-0005", "item-0004", "item-0003"]);
    }

    #[test]
    fn undated_items_go_last_and_times_compare_as_instants() {
        let mut items = vec![
            ("none", None),
            ("micros", millis(Some("2026-11-30T09:34:06.682158Z"))),
            ("millis", millis(Some("2026-11-30T09:34:06.9Z"))),
            ("older", millis(Some("2026-11-29T14:59:11.160Z"))),
        ];
        sort_newest(&mut items, &|i: &(&str, Option<i64>)| i.1);
        let order: Vec<_> = items.iter().map(|i| i.0).collect();
        assert_eq!(order, ["millis", "micros", "older", "none"]);
    }

    #[test]
    fn artifacts_split_across_pages_are_joined() {
        let artifact = |digest: &str, tag: &str, pushed: &str| Artifact {
            digest: digest.into(),
            kind: None,
            media_type: None,
            size_bytes: 1,
            tags: vec![Tag {
                name: tag.into(),
                immutable: false,
                pushed_at: Some(pushed.into()),
                pulled_at: None,
            }],
            pushed_at: Some(pushed.into()),
            pulled_at: None,
            platforms: None,
        };
        let mut items = vec![
            artifact("sha256:a", "v1", "2026-01-01T00:00:00Z"),
            artifact("sha256:b", "v2", "2026-01-02T00:00:00Z"),
            artifact("sha256:a", "latest", "2026-01-03T00:00:00Z"),
        ];
        merge_artifacts(&mut items);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].tags.len(), 2);
        assert_eq!(items[0].pushed_at.as_deref(), Some("2026-01-03T00:00:00Z"));
    }
}
