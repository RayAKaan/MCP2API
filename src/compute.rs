use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value as V, json};
use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
};

#[derive(Clone, Deserialize, Serialize, Default)]
#[serde(deny_unknown_fields)]
pub struct View {
    pub pointer: Option<String>,
    pub range: Option<(String, i64, i64)>,
    pub unique: Option<String>,
    pub expect: Option<usize>,
    pub filter: Option<(String, V)>,
    pub distinct: Option<String>,
    pub sort: Option<String>,
    #[serde(default)]
    pub descending: bool,
    pub fields: Option<Vec<String>>,
    pub limit: Option<usize>,
    pub aggregate: Option<String>,
}
pub fn extract(raw: &V) -> Result<V> {
    ensure!(raw.get("isError") != Some(&V::Bool(true)), "upstream error");
    if let Some(v) = raw.get("structuredContent") {
        return Ok(v.clone());
    }
    let blocks = raw["content"].as_array().context("no content")?;
    ensure!(
        blocks.len() == 1,
        "projection requires one JSON block or structuredContent"
    );
    serde_json::from_str(blocks[0]["text"].as_str().context("non-text block")?)
        .context("invalid or incomplete JSON")
}
fn scalar(v: &V) -> bool {
    v.is_string() || v.is_number() || v.is_boolean()
}
pub(crate) fn order(a: &V, b: &V) -> Ordering {
    match (a, b) {
        (V::Number(x), V::Number(y)) => {
            if let (Some(i), Some(j)) = (x.as_i64(), y.as_i64()) {
                return i.cmp(&j);
            }
            if let (Some(i), Some(j)) = (x.as_u64(), y.as_u64()) {
                return i.cmp(&j);
            }
            if x.is_i64() && y.is_u64() {
                return Ordering::Less;
            }
            if y.is_i64() && x.is_u64() {
                return Ordering::Greater;
            }
            x.as_f64()
                .partial_cmp(&y.as_f64())
                .unwrap_or(Ordering::Equal)
        }
        _ => a.as_str().cmp(&b.as_str()),
    }
}
pub fn view(v: V, s: &View) -> Result<V> {
    Ok(traced_view(v, s)?.0)
}
pub fn traced_view(mut v: V, s: &View) -> Result<(V, V)> {
    if let Some(p) = &s.pointer {
        v = v.pointer_mut(p).context("missing JSON pointer")?.take()
    }
    let rows = v.as_array_mut().context("expected array")?;
    let n = rows.len();
    ensure!(n <= 100000, "row budget exceeded");
    if let Some(e) = s.expect {
        ensure!(e == n, "row count mismatch")
    }
    if let Some(k) = &s.unique {
        let mut keys = HashSet::new();
        ensure!(
            rows.iter().all(|v| scalar(&v[k]) && keys.insert(&v[k])),
            "missing or duplicate identity"
        );
    }
    let mut rows = std::mem::take(rows)
        .into_iter()
        .enumerate()
        .collect::<Vec<_>>();
    if let Some((k, a, b)) = &s.range {
        ensure!(
            a <= b && rows.iter().all(|(_, v)| v[k].is_i64()),
            "invalid integer range"
        );
        rows.retain(|(_, v)| (*a..=*b).contains(&v[k].as_i64().unwrap()))
    }
    if let Some((k, x)) = &s.filter {
        ensure!(
            rows.iter().all(|(_, r)| r.get(k).is_some()),
            "filter field missing"
        );
        rows.retain(|(_, r)| r[k] == *x)
    }
    if let Some(k) = &s.sort {
        ensure!(
            rows.iter().all(|(_, r)| r[k].is_number())
                || rows.iter().all(|(_, r)| r[k].is_string()),
            "inconsistent sort field"
        );
        rows.sort_by(|(_, a), (_, b)| {
            let o = order(&a[k], &b[k]);
            if s.descending { o.reverse() } else { o }
        })
    }
    if let Some(k) = &s.distinct {
        let mut seen = HashSet::new();
        ensure!(
            rows.iter().all(|(_, r)| scalar(&r[k])),
            "missing distinct key"
        );
        rows.retain(|(_, r)| seen.insert(r[k].clone()))
    }
    let matched = rows.len();
    if let Some(a) = &s.aggregate {
        ensure!(
            s.limit.is_none() && s.fields.is_none(),
            "aggregate before projection only"
        );
        let value = if a == "count" {
            json!(matched)
        } else if let Some(k) = a.strip_prefix("sum:") {
            let mut t = 0i64;
            for (_, r) in rows.iter() {
                t = t
                    .checked_add(r[k].as_i64().context("integer required")?)
                    .context("sum overflow")?
            }
            json!(t)
        } else {
            bail!("unknown aggregate")
        };
        return Ok((
            json!({"input":n,"matched":matched,"value":value}),
            json!({"contributors":rows.iter().map(|x|x.0).collect::<Vec<_>>() }),
        ));
    }
    if let Some(l) = s.limit {
        rows.truncate(l)
    }
    if let Some(fields) = &s.fields {
        ensure!(fields.len() <= 64, "field budget exceeded");
        for (_, r) in rows.iter_mut() {
            let o = r.as_object_mut().context("expected object")?;
            ensure!(
                fields.iter().all(|f| o.contains_key(f)),
                "missing output field"
            );
            o.retain(|k, _| fields.contains(k))
        }
    }
    let mut out = json!({"input":n,"matched":matched,"omitted":matched-rows.len()});
    let ids = rows.iter().map(|x| x.0).collect::<Vec<_>>();
    out["rows"] = V::Array(rows.into_iter().map(|x| x.1).collect());
    Ok((
        out,
        json!({"source_indices":ids,"input":n,"matched":matched}),
    ))
}
pub fn join(left: &V, right: &V, l: &str, r: &str) -> Result<V> {
    Ok(traced_join(left, right, l, r)?.0)
}
pub fn traced_join(left: &V, right: &V, l: &str, r: &str) -> Result<(V, V)> {
    let a = left.as_array().context("expected left array")?;
    let b = right.as_array().context("expected right array")?;
    ensure!(
        a.len() <= 100000 && b.len() <= 100000,
        "join row budget exceeded"
    );
    let mut hits = vec![None; a.len()];
    if b.len() <= a.len() {
        let mut index = HashMap::new();
        for (j, row) in b.iter().enumerate() {
            ensure!(
                scalar(&row[r]) && index.insert(&row[r], j).is_none(),
                "missing or ambiguous right key"
            )
        }
        for (i, row) in a.iter().enumerate() {
            ensure!(scalar(&row[l]), "missing left key");
            hits[i] = index.get(&row[l]).copied()
        }
    } else {
        let mut index: HashMap<&V, Vec<usize>> = HashMap::new();
        for (i, row) in a.iter().enumerate() {
            ensure!(scalar(&row[l]), "missing left key");
            index.entry(&row[l]).or_default().push(i)
        }
        let mut seen = HashSet::new();
        for (j, row) in b.iter().enumerate() {
            ensure!(
                scalar(&row[r]) && seen.insert(&row[r]),
                "missing or ambiguous right key"
            );
            if let Some(list) = index.get(&row[r]) {
                for i in list {
                    hits[*i] = Some(j)
                }
            }
        }
    }
    let mut out = vec![];
    let mut pairs = vec![];
    let mut size = 0;
    for (i, j) in hits.into_iter().enumerate() {
        if let Some(j) = j {
            size += serde_json::to_vec(&a[i])?.len() + serde_json::to_vec(&b[j])?.len() + 20;
            ensure!(size <= 16_777_216, "join budget exceeded");
            out.push(json!({"left":a[i],"right":b[j]}));
            pairs.push([i, j])
        }
    }
    Ok((
        V::Array(out),
        json!({"indexed":if a.len()<b.len(){"left"}else{"right"},"left_rows":a.len(),"right_rows":b.len(),"pairs":pairs}),
    ))
}
