use super::*;
use std::{cmp::Ordering, collections::BinaryHeap};
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pages {
    pub offset: String,
    pub size: usize,
    pub total: usize,
}
#[derive(Eq)]
struct Item {
    key: V,
    idx: usize,
    desc: bool,
    row: V,
}
impl PartialEq for Item {
    fn eq(&self, r: &Self) -> bool {
        self.cmp(r) == Ordering::Equal
    }
}
impl PartialOrd for Item {
    fn partial_cmp(&self, r: &Self) -> Option<Ordering> {
        Some(self.cmp(r))
    }
}
impl Ord for Item {
    fn cmp(&self, r: &Self) -> Ordering {
        let ord = compute::order(&self.key, &r.key);
        (if self.desc { ord.reverse() } else { ord }).then(self.idx.cmp(&r.idx))
    }
}
#[derive(Default)]
pub struct Reducer {
    heap: BinaryHeap<Item>,
    n: usize,
    hits: usize,
    sum: i64,
    kind: Option<bool>,
    bytes: usize,
}
impl Reducer {
    pub fn supports(s: &View) -> bool {
        s.distinct.is_none()
            && s.unique.is_none()
            && ((s.aggregate.is_none() && s.limit.is_some_and(|k| k <= 4096))
                || (s.aggregate.is_some()
                    && s.fields.is_none()
                    && s.limit.is_none()
                    && s.sort.is_none()))
    }
    pub fn push(&mut self, mut v: V, s: &View, count: usize) -> Result<()> {
        ensure!(
            Self::supports(s),
            "pages need a bounded limit or count/sum without distinct or unique"
        );
        if let Some(p) = &s.pointer {
            v = v.pointer_mut(p).context("missing JSON pointer")?.take()
        }
        let V::Array(rows) = v else {
            bail!("expected page array")
        };
        ensure!(rows.len() == count, "page length mismatch");
        for row in rows {
            let idx = self.n;
            self.n += 1;
            if let Some((k, a, b)) = &s.range {
                ensure!(a <= b, "invalid integer range");
                if !(a..=b).contains(&&row[k].as_i64().context("integer required")?) {
                    continue;
                }
            }
            if let Some((k, x)) = &s.filter
                && row.get(k).context("missing filter field")? != x
            {
                continue;
            }
            self.hits += 1;
            if let Some(a) = &s.aggregate {
                if a != "count" {
                    let k = a.strip_prefix("sum:").context("unknown aggregate")?;
                    self.sum = self
                        .sum
                        .checked_add(row[k].as_i64().context("integer required")?)
                        .context("sum overflow")?
                }
                continue;
            }
            let key = if let Some(k) = &s.sort {
                let x = &row[k];
                ensure!(x.is_number() || x.is_string(), "invalid sort field");
                ensure!(
                    *self.kind.get_or_insert(x.is_string()) == x.is_string(),
                    "mixed sort fields"
                );
                x.clone()
            } else {
                V::Null
            };
            let limit = s.limit.unwrap();
            let item = Item {
                key,
                idx,
                desc: s.descending,
                row,
            };
            if limit == 0 {
                continue;
            }
            if self.heap.len() == limit {
                if &item >= self.heap.peek().unwrap() {
                    continue;
                }
                self.bytes -= serde_json::to_vec(&self.heap.pop().unwrap().row)?.len();
            }
            self.bytes += serde_json::to_vec(&item.row)?.len();
            ensure!(self.bytes <= MAX, "retained row budget exceeded");
            self.heap.push(item)
        }
        Ok(())
    }
    pub fn finish(self, s: &View) -> Result<(V, V)> {
        ensure!(s.expect.is_none_or(|n| self.n == n), "row count mismatch");
        if let Some(a) = &s.aggregate {
            let value = if a == "count" {
                self.hits as i64
            } else {
                ensure!(a.starts_with("sum:"), "unknown aggregate");
                self.sum
            };
            return Ok((
                json!({"input":self.n,"matched":self.hits,"value":value}),
                json!({"reduction":a,"contributors":self.hits}),
            ));
        }
        let entries = self.heap.into_sorted_vec();
        let ids = entries.iter().map(|i| i.idx).collect::<Vec<_>>();
        let mut out = view(
            V::Array(entries.into_iter().map(|i| i.row).collect()),
            &View {
                fields: s.fields.clone(),
                ..Default::default()
            },
        )?;
        out["input"] = json!(self.n);
        out["matched"] = json!(self.hits);
        out["omitted"] = json!(self.hits - ids.len());
        Ok((
            out,
            json!({"source_indices":ids,"input":self.n,"matched":self.hits}),
        ))
    }
}
pub fn take(mut raw: V) -> Result<V> {
    if let Some(x) = raw.get_mut("structuredContent") {
        return Ok(x.take());
    }
    extract(&raw)
}
pub fn project(v: V, s: &View) -> Result<(V, V)> {
    if Reducer::supports(s)
        && s.pointer.is_none()
        && s.sort.is_some()
        && s.limit.is_some_and(|n| n <= 128)
    {
        let n = v.as_array().context("expected rows")?.len();
        ensure!(n <= 100000, "row budget exceeded");
        let mut r = Reducer::default();
        r.push(v, s, n)?;
        r.finish(s)
    } else {
        compute::traced_view(v, s)
    }
}
pub fn finish(mut parts: Vec<V>, p: &Plan) -> Result<(V, V)> {
    if let Some(g) = &p.group {
        return group::finish(&parts[0], g);
    }
    let mut stages = vec![];
    let compose = p.join.is_some() || p.combine.is_some();
    for (i, (x, c)) in parts.iter_mut().zip(&p.calls).enumerate() {
        if compose || c.view.is_some() {
            *x = take(x.take())?;
        }
        if let Some(s) = &c.view {
            let (mut result, trace) = project(x.take(), s)?;
            stages.push(json!({"step":i,"counts":trace}));
            *x = if compose {
                result["rows"].take()
            } else {
                result
            }
        }
    }
    let value = if let Some([a, b]) = &p.join {
        let (joined, indices) = compute::traced_join(&parts[0], &parts[1], a, b)?;
        stages.push(json!({"join":indices}));
        let (v, trace) = project(joined, &p.combine.clone().unwrap_or_default())?;
        stages.push(trace);
        v
    } else if let Some(s) = &p.combine {
        let mut all = vec![];
        for mut v in parts {
            all.append(v.as_array_mut().context("expected page array")?)
        }
        let (v, trace) = project(V::Array(all), s)?;
        stages.push(trace);
        v
    } else if parts.len() == 1 {
        parts.pop().unwrap()
    } else {
        V::Array(parts)
    };
    Ok((value, json!({"stages":stages})))
}
