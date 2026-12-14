//! The same work on every element, shared among the machine's cores when there is enough of it.
//!
//! Each element's work is its own multiplication on the curve and touches nothing else, and the results come back
//! in the elements' order, so the bytes are the same however many cores there are. Secrets are never made here.
//! The browser's WebAssembly has one thread and does the work in order.

/// Below this many elements the cost of starting threads is more than they save.
const ENOUGH: usize = 96;

/// `work(i, &items[i])` for every element, in order.
pub(crate) fn map<T: Sync, U: Send>(items: &[T], work: impl Fn(usize, &T) -> U + Sync) -> Vec<U> {
    let threads = threads().min(items.len() / (ENOUGH / 2).max(1)).max(1);
    if items.len() < ENOUGH || threads < 2 {
        return items.iter().enumerate().map(|(i, item)| work(i, item)).collect();
    }
    let size = items.len().div_ceil(threads);
    let work = &work;
    std::thread::scope(|scope| {
        let handles: Vec<_> = items
            .chunks(size)
            .enumerate()
            .map(|(c, chunk)| {
                scope.spawn(move || {
                    chunk.iter().enumerate().map(|(i, item)| work(c * size + i, item)).collect::<Vec<U>>()
                })
            })
            .collect();
        let mut out = Vec::with_capacity(items.len());
        for handle in handles {
            match handle.join() {
                Ok(part) => out.extend(part),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        out
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn threads() -> usize {
    // PSI_THREADS=1 keeps to one core, for measuring.
    if let Some(n) = std::env::var("PSI_THREADS").ok().and_then(|v| v.parse::<usize>().ok()) {
        return n.max(1);
    }
    std::thread::available_parallelism().map_or(1, |n| n.get()).min(16)
}

#[cfg(target_arch = "wasm32")]
fn threads() -> usize {
    1
}

#[cfg(test)]
mod tests {
    #[test]
    fn results_come_back_in_order_whatever_the_size() {
        for size in [0, 1, 95, 96, 97, 500, 1001] {
            let items: Vec<usize> = (0..size).collect();
            let out = super::map(&items, |i, item| (i, item * 2));
            assert_eq!(out, items.iter().map(|i| (*i, i * 2)).collect::<Vec<_>>(), "{size} elements");
        }
    }
}
