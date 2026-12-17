//! Integer group totals with deterministic ranking. Text arrays can be folded one row at a time.
use super::*;
use serde::de::{Deserializer, Error, SeqAccess, Visitor};
use std::collections::HashMap;
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub key: String,
    pub sum: String,
    pub filter: Option<(String, V)>,
    pub limit: usize,
    #[serde(default)]
    pub materialize: bool,
}
#[derive(Default)]
struct Totals {
    input: usize,
    matched: usize,
    data: HashMap<String, (i64, usize)>,
}
impl Totals {
    fn add(&mut self, r: &V, g: &Group) -> Result<()> {
        self.input += 1;
        ensure!(
            self.input <= 100000 && r.is_object(),
            "invalid row or row budget"
        );
        if let Some((field, value)) = &g.filter
            && r.get(field).context("missing filter")? != value
        {
            return Ok(());
        }
        let k = r[&g.key].as_str().context("string group key required")?;
        let amount = r[&g.sum].as_i64().context("integer amount required")?;
        let item = self.data.entry(k.into()).or_default();
        item.0 = item.0.checked_add(amount).context("sum overflow")?;
        item.1 += 1;
        self.matched += 1;
        ensure!(self.data.len() <= 16384, "group budget");
        Ok(())
    }
}
struct Fold<'a>(&'a Group);
impl<'de> Visitor<'de> for Fold<'_> {
    type Value = Totals;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("array of records")
    }
    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> std::result::Result<Totals, S::Error> {
        let mut t = Totals::default();
        while let Some(r) = seq.next_element::<V>()? {
            t.add(&r, self.0).map_err(S::Error::custom)?;
        }
        Ok(t)
    }
}
pub fn finish(raw: &V, g: &Group) -> Result<(V, V)> {
    let mut t = Totals::default();
    if let Some(data) = raw.get("structuredContent") {
        for row in data.as_array().context("expected structured array")? {
            t.add(row, g)?;
        }
    } else {
        ensure!(
            raw["content"].as_array().is_some_and(|a| a.len() == 1)
                && raw["content"][0]["type"] == "text",
            "one text block required"
        );
        let s = raw["content"][0]["text"]
            .as_str()
            .context("text required")?;
        if g.materialize {
            for row in &serde_json::from_str::<Vec<V>>(s)? {
                t.add(row, g)?;
            }
        } else {
            let mut de = serde_json::Deserializer::from_str(s);
            t = de.deserialize_seq(Fold(g))?;
            de.end()?;
        }
    }
    let mut items: Vec<_> = t.data.into_iter().collect();
    let groups = items.len();
    type Item = (String, (i64, usize));
    let cmp = |a: &Item, b: &Item| b.1.0.cmp(&a.1.0).then(a.0.cmp(&b.0));
    if !g.materialize && groups > g.limit {
        items.select_nth_unstable_by(g.limit, cmp);
        items.truncate(g.limit);
    }
    items.sort_unstable_by(cmp);
    let rows = items
        .into_iter()
        .take(g.limit)
        .map(|(key, (total, count))| json!({"key":key,"total":total,"count":count}))
        .collect::<Vec<_>>();
    let trace = json!({"input":t.input,"matched":t.matched,"groups":groups,"omitted":groups-rows.len(),"truncated":groups>rows.len()});
    let mut result = trace.clone();
    result["rows"] = V::Array(rows);
    Ok((result, trace))
}
