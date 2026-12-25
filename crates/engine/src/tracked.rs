//! Data that knows when it changed. The records and globals of a table
//! are public and written from many places; [`Tracked`] gives them a stamp
//! that every write raises, so that what is computed from them (related
//! sets, value lists, totals, "did the script change data?") is kept until
//! they change instead of being computed again.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// `T` with a stamp: taking it mutably gives it a new one, never used
/// before in the process. Two with the same stamp hold the same data. A
/// clone shares the data until one of the two is written.
#[derive(Default)]
pub struct Tracked<T> {
    inner: Arc<T>,
    stamp: u64,
}

fn next() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

impl<T> Tracked<T> {
    pub fn stamp(&self) -> u64 {
        self.stamp
    }
    /// Gives a new stamp, after a change made through [`Self::quiet`].
    pub fn changed(&mut self) {
        self.stamp = next();
    }
}

impl<T: Clone> Tracked<T> {
    /// The data itself.
    pub fn into_inner(self) -> T {
        Arc::unwrap_or_clone(self.inner)
    }
    /// The data to edit without a new stamp: the caller must call
    /// [`Self::changed`] when it did change something.
    pub fn quiet(&mut self) -> &mut T {
        Arc::make_mut(&mut self.inner)
    }
}

impl<T> Clone for Tracked<T> {
    fn clone(&self) -> Self {
        Tracked {
            inner: self.inner.clone(),
            stamp: self.stamp,
        }
    }
}

impl<T> From<T> for Tracked<T> {
    fn from(v: T) -> Self {
        Tracked {
            inner: Arc::new(v),
            stamp: next(),
        }
    }
}

impl<T> Deref for Tracked<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.inner
    }
}

impl<T: Clone> DerefMut for Tracked<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.changed();
        self.quiet()
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Tracked<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (**self).fmt(f)
    }
}

impl<T: PartialEq> PartialEq for Tracked<T> {
    fn eq(&self, o: &Self) -> bool {
        **self == **o
    }
}

impl<'a, T> IntoIterator for &'a Tracked<T>
where
    &'a T: IntoIterator,
{
    type Item = <&'a T as IntoIterator>::Item;
    type IntoIter = <&'a T as IntoIterator>::IntoIter;
    fn into_iter(self) -> Self::IntoIter {
        (&**self).into_iter()
    }
}

impl<'a, T: Clone> IntoIterator for &'a mut Tracked<T>
where
    &'a mut T: IntoIterator,
{
    type Item = <&'a mut T as IntoIterator>::Item;
    type IntoIter = <&'a mut T as IntoIterator>::IntoIter;
    fn into_iter(self) -> Self::IntoIter {
        (&mut **self).into_iter()
    }
}

impl<T: Clone + IntoIterator> IntoIterator for Tracked<T> {
    type Item = T::Item;
    type IntoIter = T::IntoIter;
    fn into_iter(self) -> Self::IntoIter {
        self.into_inner().into_iter()
    }
}

/// How much work was done, for the tests on large files: they count field
/// values read, not seconds. Nothing is counted in a release build.
pub mod work {
    use std::cell::Cell;
    thread_local!(static READS: Cell<u64> = const { Cell::new(0) });

    pub(crate) fn read() {
        if cfg!(debug_assertions) {
            READS.with(|c| c.set(c.get() + 1));
        }
    }

    /// Field values read on this thread while `f` ran, and its result.
    pub fn reads<R>(f: impl FnOnce() -> R) -> (u64, R) {
        let before = READS.with(Cell::get);
        let r = f();
        (READS.with(Cell::get) - before, r)
    }
}

#[cfg(test)]
mod tests {
    use super::Tracked;

    #[test]
    fn every_write_gives_a_new_stamp_and_a_clone_is_not_copied() {
        let mut a: Tracked<Vec<i32>> = vec![1, 2].into();
        let kept = a.clone();
        assert_eq!((a.stamp(), a.as_ptr()), (kept.stamp(), kept.as_ptr()));
        a[0] = 5;
        assert_ne!(a.stamp(), kept.stamp());
        assert_eq!((a[0], kept[0]), (5, 1));
        let s = a.stamp();
        a.quiet()[0] = 6;
        assert_eq!(a.stamp(), s);
        a.changed();
        assert_ne!(a.stamp(), s);
        // Put back as it was (a reverted transaction): the old stamp.
        a = kept.clone();
        assert_eq!(a.stamp(), kept.stamp());
    }
}
