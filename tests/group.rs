use mcp2api::group::{Group, finish};
use serde_json::json;
fn group() -> Group {
    serde_json::from_value(json!({"key":"k","sum":"v","limit":1})).unwrap()
}
#[test]
fn rejects_trailing_or_incomplete_data() {
    for text in ["[]false", "[", "[{\"k\":\"a\",\"v\":true}]", "{}"] {
        assert!(finish(&json!({"content":[{"type":"text","text":text}]}), &group()).is_err());
    }
}
#[test]
fn equal_totals_break_ties_by_key() {
    let data = json!({"structuredContent":[{"k":"b","v":5},{"k":"a","v":6},{"k":"a","v":-1}]});
    let v = finish(&data, &group()).unwrap().0;
    assert_eq!(v["rows"], json!([{"key":"a","count":2,"total":5}]));
    assert_eq!(v["omitted"], 1);
}
#[test]
fn refuses_excess_groups() {
    let items: Vec<_> = (0..16385)
        .map(|i| json!({"k":i.to_string(),"v":1}))
        .collect();
    assert!(finish(&json!({"structuredContent":items}), &group()).is_err());
}
