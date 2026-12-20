//! Does the same thing to many items at the same time.

use std::sync::atomic::{AtomicUsize, Ordering};

/// Stack for a thread that goes through code: the compiler calls itself for each level of nested code.
pub const STACK: usize = 256 << 20;

/// What `f` gives for each item, in the order of the items, using all processors. `f` must not depend on what
/// happens to other items, so that the result is always the same.
pub fn each<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(items.len());
    if threads < 2 {
        return items.iter().map(f).collect();
    }
    // Enough pieces that nobody waits long for the last one, and not more.
    let size = items.len().div_ceil(threads * 8);
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done: Vec<(usize, Vec<R>)> = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(piece) = items.get(i * size..).filter(|p| !p.is_empty()) else { return done };
            done.push((i, piece[..size.min(piece.len())].iter().map(&f).collect()));
        }
    };
    let mut done = std::thread::scope(|s| {
        // A thread that cannot start leaves its work to the others.
        let others: Vec<_> = (1..threads).filter_map(|_| std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, work).ok()).collect();
        let mut done = work();
        for t in others {
            done.extend(t.join().unwrap_or_else(|e| std::panic::resume_unwind(e)));
        }
        done
    });
    done.sort_unstable_by_key(|(i, _)| *i);
    done.into_iter().flat_map(|(_, r)| r).collect()
}
