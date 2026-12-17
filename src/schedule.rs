use super::*;
use std::{collections::VecDeque, sync::Mutex as Lock};
#[derive(Default)]
struct Stats {
    busy: usize,
    limit: usize,
    streak: usize,
    fail: usize,
    timeouts: usize,
    rates: usize,
    history: VecDeque<(u64, usize)>,
    pause: Option<Instant>,
    since: Option<Instant>,
    done: usize,
}
#[derive(Default)]
pub struct Scheduler {
    servers: Lock<Map<String, Stats>>,
}
pub struct Ticket<'a> {
    s: &'a Scheduler,
    name: String,
    at: Instant,
    ceiling: usize,
    ok: bool,
    size: usize,
    limited: bool,
    timed: bool,
}
impl Ticket<'_> {
    pub fn finish(&mut self, ok: bool, size: usize, limited: bool, timed: bool) {
        self.ok = ok;
        self.size = size;
        self.limited = limited;
        self.timed = timed
    }
}
impl Drop for Ticket<'_> {
    fn drop(&mut self) {
        let mut map = self.s.servers.lock().unwrap();
        let q = map.get_mut(&self.name).unwrap();
        q.busy -= 1;
        q.done += 1;
        let us = self.at.elapsed().as_micros() as u64;
        if q.history.len() == 64 {
            q.history.pop_front();
        }
        q.history.push_back((us, self.size));
        if !self.ok || us > 2_000_000 {
            q.limit = (q.limit.min(self.ceiling) / 2).max(1);
            q.streak = 0;
            q.fail += usize::from(!self.ok);
            q.timeouts += usize::from(self.timed);
            q.rates += usize::from(self.limited);
            if self.limited {
                q.pause = Some(Instant::now() + Duration::from_secs(1))
            }
        } else {
            q.streak += 1;
            if q.streak >= 8 {
                q.streak = 0;
                q.limit = (q.limit + 1).min(self.ceiling)
            }
        }
    }
}
impl Scheduler {
    pub async fn acquire(&self, name: &str, max: usize) -> Result<Ticket<'_>> {
        ensure!((1..=8).contains(&max), "invalid server limit");
        loop {
            {
                let mut map = self.servers.lock().unwrap();
                let q = map.entry(name.into()).or_default();
                q.since.get_or_insert_with(Instant::now);
                if q.limit == 0 {
                    q.limit = 2.min(max)
                }
                if q.busy < q.limit.min(max) && q.pause.is_none_or(|t| t <= Instant::now()) {
                    q.busy += 1;
                    return Ok(Ticket {
                        s: self,
                        name: name.into(),
                        at: Instant::now(),
                        ceiling: max,
                        ok: false,
                        size: 0,
                        limited: false,
                        timed: false,
                    });
                }
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }
    pub fn stats(&self, name: &str, max: usize) -> V {
        let map = self.servers.lock().unwrap();
        let Some(q) = map.get(name) else {
            return json!({"limit":max.min(2),"samples":0});
        };
        let mut t = q.history.iter().map(|r| r.0).collect::<Vec<_>>();
        t.sort_unstable();
        let n = t.len().max(1);
        json!({"limit":q.limit.min(max),"inflight":q.busy,"samples":t.len(),"failure_count":q.fail,"timeouts":q.timeouts,"rate_limits":q.rates,"mean_us":t.iter().sum::<u64>()/n as u64,"p95_us":t.get((n*95).div_ceil(100)-1),"mean_bytes":q.history.iter().map(|r|r.1).sum::<usize>()/n,"calls_per_sec":q.done as f64/q.since.unwrap().elapsed().as_secs_f64().max(0.001)})
    }
}
