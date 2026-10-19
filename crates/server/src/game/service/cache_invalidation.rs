//! What `POST /api/admin/invalidate` clears.

/// One cache an admin edit can make stale.
pub trait CacheInvalidation: Send + Sync {
    fn invalidate_cache(&self);
}
