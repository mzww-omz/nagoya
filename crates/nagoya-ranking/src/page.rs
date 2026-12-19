//! Bounded pagination.

use thiserror::Error;

/// Maximum page size for ranking queries.
pub const MAX_PAGE_LIMIT: u32 = 100;

/// A bounded page request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    pub offset: u32,
    pub limit: u32,
}

/// Pagination errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PageError {
    #[error("page limit {0} exceeds the maximum {MAX_PAGE_LIMIT}")]
    LimitTooLarge(u32),
    #[error("page limit must be at least 1")]
    LimitTooSmall,
}

impl PageRequest {
    /// Create a page request, enforcing `1..=MAX_PAGE_LIMIT`.
    pub fn new(offset: u32, limit: u32) -> Result<Self, PageError> {
        if limit == 0 {
            return Err(PageError::LimitTooSmall);
        }
        if limit > MAX_PAGE_LIMIT {
            return Err(PageError::LimitTooLarge(limit));
        }
        Ok(Self { offset, limit })
    }

    /// The first page with the maximum limit.
    pub fn first() -> Self {
        Self {
            offset: 0,
            limit: MAX_PAGE_LIMIT,
        }
    }
}

/// A page of query results.
#[derive(Debug, Clone, PartialEq)]
pub struct Page<T> {
    pub items: Vec<T>,
    /// Total number of matching rows (before pagination).
    pub total: u64,
    pub offset: u32,
    pub limit: u32,
}

impl<T> Page<T> {
    /// Construct a page, applying the request to the full result set.
    pub fn of(items: Vec<T>, total: u64, request: PageRequest) -> Self {
        Self {
            items,
            total,
            offset: request.offset,
            limit: request.limit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_requests_are_bounded() {
        assert!(PageRequest::new(0, 1).is_ok());
        assert!(PageRequest::new(0, MAX_PAGE_LIMIT).is_ok());
        assert_eq!(PageRequest::new(0, 0), Err(PageError::LimitTooSmall));
        assert_eq!(
            PageRequest::new(0, MAX_PAGE_LIMIT + 1),
            Err(PageError::LimitTooLarge(MAX_PAGE_LIMIT + 1))
        );
        assert_eq!(PageRequest::first().limit, MAX_PAGE_LIMIT);
    }
}
