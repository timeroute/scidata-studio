//! In-memory cache for decoded data slices.

use std::sync::Arc;

use data_core::{DataArray, DimensionSelection};
use moka::sync::Cache;
use serde_json::to_string;

#[derive(Clone, Hash, PartialEq, Eq)]
struct CacheKey(String);

impl CacheKey {
    fn from_parts(dataset_id: &str, variable: &str, selection: &DimensionSelection) -> Self {
        let sel = to_string(selection).unwrap_or_default();
        Self(format!("{dataset_id}|{variable}|{sel}"))
    }
}

#[derive(Clone)]
pub struct SliceCache {
    inner: Cache<CacheKey, Arc<DataArray>>,
}

impl SliceCache {
    pub fn new(max_capacity: u64) -> Self {
        Self {
            inner: Cache::builder().max_capacity(max_capacity).build(),
        }
    }

    pub fn get(
        &self,
        dataset_id: &str,
        variable: &str,
        selection: &DimensionSelection,
    ) -> Option<Arc<DataArray>> {
        self.inner
            .get(&CacheKey::from_parts(dataset_id, variable, selection))
    }

    pub fn insert(
        &self,
        dataset_id: &str,
        variable: &str,
        selection: &DimensionSelection,
        array: DataArray,
    ) -> Arc<DataArray> {
        let key = CacheKey::from_parts(dataset_id, variable, selection);
        let arc = Arc::new(array);
        self.inner.insert(key, arc.clone());
        arc
    }

    pub fn invalidate_dataset(&self, dataset_id: &str) {
        // moka sync Cache has no predicate invalidation; clear all for correctness.
        let _ = dataset_id;
        self.inner.invalidate_all();
    }

    pub fn clear(&self) {
        self.inner.invalidate_all();
    }
}

impl Default for SliceCache {
    fn default() -> Self {
        Self::new(128)
    }
}
