use mcp2api::{
    compute::{View, view},
    pipeline::project,
};
use serde_json::{Value, json};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};
struct Count;
static N: AtomicUsize = AtomicUsize::new(0);
static B: AtomicUsize = AtomicUsize::new(0);
// Instrument only the isolated example binary. Forward layouts and pointers unchanged.
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        N.fetch_add(1, Ordering::Relaxed);
        B.fetch_add(l.size(), Ordering::Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static A: Count = Count;
fn main() {
    let s: View =
        serde_json::from_value(json!({"sort":"score","limit":5,"descending":true})).unwrap();
    for n in [100usize, 1000, 10000, 100000] {
        let mut expected = None;
        for round in 0..12 {
            for j in 0..2 {
                let heap = (round + j) % 2 == 0;
                let data = Value::Array((0..n).map(|i| json!({"id":i,"score":i*37%997})).collect());
                N.store(0, Ordering::Relaxed);
                B.store(0, Ordering::Relaxed);
                let t = Instant::now();
                let out = if heap {
                    project(data, &s).unwrap().0
                } else {
                    view(data, &s).unwrap()
                };
                let elapsed = t.elapsed().as_nanos();
                let allocations = N.load(Ordering::Relaxed);
                let bytes = B.load(Ordering::Relaxed);
                assert_eq!(expected.get_or_insert(out.clone()), &out);
                println!(
                    "{}",
                    json!({"n":n,"heap":heap,"round":round,"ns":elapsed,"allocations":allocations,"allocated_bytes":bytes})
                )
            }
        }
    }
}
