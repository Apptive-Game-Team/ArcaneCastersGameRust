//! What `POST /api/admin/invalidate` clears.

/// One cache an admin edit can make stale.
pub trait CacheInvalidation: Send + Sync {
    fn invalidate_cache(&self);
}

/// `MagicPreviewService.invalidate()`: the preview track fills it in. Until then nothing is
/// cached, so there is nothing to clear.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoPreviewCache;

impl CacheInvalidation for NoPreviewCache {
    fn invalidate_cache(&self) {}
}
