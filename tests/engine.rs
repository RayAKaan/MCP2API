use mcp2api::{
    compute::{View, traced_join, view},
    pipeline::{Reducer, project},
};
use serde_json::{Value, json};
fn rows(n: usize) -> Value {
    Value::Array((0..n).map(|i| json!({"id":i,"score":i*37%997})).collect())
}
#[test]
fn top_matches_sort() {
    for desc in [false, true] {
        for k in [0, 1, 5, 64, 128] {
            let s:View=serde_json::from_value(json!({"sort":"score","limit":k,"descending":desc,"fields":["id"],"range":["id",27,3100]})).unwrap();
            let a = project(rows(4000), &s).unwrap();
            assert_eq!(a.0, view(rows(4000), &s).unwrap());
            assert_eq!(
                a.1["source_indices"],
                Value::Array(
                    a.0["rows"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|r| r["id"].clone())
                        .collect()
                )
            )
        }
    }
}
#[test]
fn incremental_sum() {
    let mut r = Reducer::default();
    let s: View = serde_json::from_value(json!({"aggregate":"sum:id","expect":2000})).unwrap();
    for _ in 0..2 {
        r.push(rows(1000), &s, 1000).unwrap()
    }
    assert_eq!(r.finish(&s).unwrap().0["value"], 999000)
}
#[test]
fn reject_short() {
    let mut r = Reducer::default();
    let s: View = serde_json::from_value(json!({"aggregate":"count"})).unwrap();
    assert!(r.push(rows(2), &s, 3).is_err())
}
#[test]
fn join_both_sides() {
    for (n, m) in [(3, 5), (5, 3)] {
        let (r, t) = traced_join(&rows(n), &rows(m), "id", "id").unwrap();
        assert_eq!(t["pairs"], json!([[0, 0], [1, 1], [2, 2]]));
        assert_eq!(r[2]["left"]["id"], 2);
        assert_eq!(r[2]["right"]["id"], 2)
    }
}
