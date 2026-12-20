use mcp2api::{Config, interface::search, load, save};
use serde_json::json;

#[test]
fn config_accepts_a_single_utf8_bom() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("cfg.json");
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend(serde_json::to_vec(&Config::default()).unwrap());
    std::fs::write(&p, bytes).unwrap();
    assert!(load(&p).is_ok());
}

#[test]
fn config_roundtrips_without_bom() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("cfg.json");
    save(&p, &Config::default()).unwrap();
    let raw = std::fs::read(&p).unwrap();
    assert!(!raw.starts_with(&[0xEF, 0xBB, 0xBF]));
    assert!(load(&p).is_ok());
}

#[test]
fn search_explains_empty_results() {
    let cat =
        json!({"operations":[{"id":"demo.scores","tool":{"description":"List sample scores"}}]});
    let hit = search(&cat, "scores");
    assert_eq!(hit["matches"], 1, "{hit}");
    assert_eq!(hit["candidates"][0]["id"], "demo.scores");
    let miss = search(&cat, "zzzz");
    assert_eq!(miss["matches"], 0);
    assert!(miss["hint"].as_str().unwrap().contains("no approved tool"));
    let empty = search(&json!({"operations":[]}), "scores");
    assert_eq!(empty["matches"], 0);
    assert!(empty["hint"].as_str().unwrap().contains("mcp2api list"));
}
