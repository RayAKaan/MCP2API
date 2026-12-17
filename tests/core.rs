use mcp2api::{
    Plan,
    compute::{extract, join, view},
    interface::{openapi, search},
};
use serde_json::{Value, json};
fn check(x: Value, q: Value) -> anyhow::Result<Value> {
    view(x, &serde_json::from_value(q)?)
}
#[test]
fn top_tie() {
    assert_eq!(
        check(
            json!([{"x":3,"k":1},{"x":3,"k":2}]),
            json!({"sort":"x","descending":true,"limit":1,"fields":["k"]})
        )
        .unwrap()["rows"],
        json!([{"k":1}])
    )
}
#[test]
fn exact() {
    assert_eq!(
        check(
            json!([{"x":9007199254740993u64},{"x":9007199254740992u64}]),
            json!({"sort":"x"})
        )
        .unwrap()["rows"][0]["x"],
        9007199254740992u64
    )
}
#[test]
fn truncated() {
    assert!(extract(&json!({"content":[{"text":"["}]})).is_err())
}
#[test]
fn upstream_error() {
    assert!(extract(&json!({"isError":true,"structuredContent":[]})).is_err())
}
#[test]
fn multi_block() {
    assert!(extract(&json!({"content":[{"text":"[]"},{"text":"proof"}]})).is_err())
}
#[test]
fn proof() {
    assert_eq!(
        extract(&json!({"structuredContent":{"x":1},"content":[]})).unwrap()["x"],
        1
    )
}
#[test]
fn ambiguous() {
    assert!(join(&json!([]), &json!([{"k":1},{"k":1}]), "k", "k").is_err())
}
#[test]
fn keys() {
    assert_eq!(
        join(&json!([{"k":"1"},{"k":1}]), &json!([{"id":1}]), "k", "id")
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    )
}
#[test]
fn missing() {
    assert!(check(json!([{}]), json!({"fields":["x"]})).is_err())
}
#[test]
fn completeness() {
    assert!(check(json!([]), json!({"expect":1})).is_err())
}
#[test]
fn overflow() {
    assert!(
        check(
            json!([{"x":i64::MAX},{"x":1}]),
            json!({"aggregate":"sum:x"})
        )
        .is_err()
    )
}
#[test]
fn pipeline() {
    assert_eq!(
        check(
            json!({"a":[{"x":1},{"x":1},{"x":2}]}),
            json!({"pointer":"/a","filter":["x",1],"distinct":"x","aggregate":"count"})
        )
        .unwrap()["value"],
        1
    )
}
#[test]
fn unknown() {
    assert!(serde_json::from_value::<Plan>(json!({"calls":[],"script":"no"})).is_err())
}
#[test]
fn mixed() {
    assert!(check(json!([{"x":"0"},{"x":0}]), json!({"sort":"x"})).is_err())
}
#[test]
fn routes() {
    let c = json!({"operations":[{"id":"a.b-c"},{"id":"a.b_c"}]});
    assert_eq!(openapi(&c)["paths"].as_object().unwrap().len(), 2);
    assert_eq!(search(&c, "unrelated")["matches"], 0)
}
#[test]
fn repeated_page() {
    assert!(check(json!([{"x":1},{"x":1}]), json!({"unique":"x","expect":2})).is_err())
}
#[test]
fn closed_range() {
    assert_eq!(
        check(json!([{"t":1},{"t":2},{"t":3}]), json!({"range":["t",1,2]})).unwrap()["matched"],
        2
    )
}
#[test]
fn schema_base() {
    let c = json!({"operations":[{"id":"a.b","tool":{"inputSchema":{"type":"object","$defs":{"n":{"type":"integer"}},"properties":{"x":{"$ref":"#/$defs/n"}}}}}]});
    let doc = openapi(&c);
    let schema = &doc["paths"]["/v1/tools/612e62"]["post"]["requestBody"]["content"]["application/json"]
        ["schema"];
    assert_eq!(schema["$id"], "urn:mcp2api:612e62");
    let v = jsonschema::validator_for(schema).unwrap();
    assert!(v.is_valid(&json!({"x":3})));
    assert!(!v.is_valid(&json!({"x":"3"})));
}
