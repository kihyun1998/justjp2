//! The bytes one decode may allocate.

use crate::error::{Jp2Error, Result};

/// The bytes one decode may still allocate, and the bytes it has counted.
///
/// A decode charges each buffer [`decode_with_limit`](crate::decode_with_limit)
/// lists before it allocates it. Every charge is cumulative: a buffer freed
/// during the decode is not given back. A charge that would take the count
/// past the limit fails with [`Jp2Error::LimitExceeded`] and leaves the count
/// unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Budget {
    limit: u64,
    used: u64,
}

impl Budget {
    /// A budget of `limit` bytes. A limit above `isize::MAX`, the most one
    /// allocation can take, is taken as `isize::MAX`.
    pub fn new(limit: u64) -> Self {
        Self {
            limit: limit.min(isize::MAX as u64),
            used: 0,
        }
    }

    /// The bytes counted so far.
    pub fn used(&self) -> u64 {
        self.used
    }

    /// Count `count` values of `T`, as [`Budget::charge_bytes`] counts their
    /// bytes.
    pub fn charge<T>(&mut self, count: u64) -> Result<()> {
        self.charge_bytes(count.saturating_mul(std::mem::size_of::<T>() as u64))
    }

    /// Count a vector of `rows` vectors of `per_row` values of `T` each.
    pub fn charge_nested<T>(&mut self, rows: u64, per_row: u64) -> Result<()> {
        self.charge::<Vec<T>>(rows)?;
        self.charge::<T>(rows.saturating_mul(per_row))
    }

    /// Count `bytes`, or fail with [`Jp2Error::LimitExceeded`] if the count
    /// would pass the limit.
    pub fn charge_bytes(&mut self, bytes: u64) -> Result<()> {
        let needed = bytes.saturating_add(self.used);
        if needed > self.limit {
            return Err(Jp2Error::LimitExceeded {
                limit: self.limit,
                needed,
            });
        }
        self.used = needed;
        Ok(())
    }
}

pub(crate) fn grow<T>(vec: &mut Vec<T>, more: usize, budget: &mut Budget) -> Result<()> {
    let needed = vec.len().saturating_add(more);
    if needed <= vec.capacity() {
        return Ok(());
    }
    let capacity = needed.max(vec.capacity().saturating_mul(2));
    budget.charge::<T>(capacity as u64)?;
    vec.reserve_exact(capacity - vec.len());
    Ok(())
}
