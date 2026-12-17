use mcp2api::interface::search;
use serde_json::{Value, json};
use std::collections::BTreeSet;
#[test]
fn search_pairs() {
    let mut names: Vec<String> =
        serde_json::from_str(include_str!("searchdata/catalog250.json")).unwrap();
    names.sort();
    let labels: Value = serde_json::from_str(include_str!("searchdata/labels.json")).unwrap();
    let cases: Vec<Vec<String>> =
        serde_json::from_str(include_str!("searchdata/unseen.json")).unwrap();
    let cat = json!({"operations":names.iter().map(|id|json!({"id":id,"tool":{"description":labels[id].as_str().map(str::to_string).unwrap_or_else(||id.replace(['.','_']," "))}})).collect::<Vec<_>>()});
    let tokens = |q: &str| {
        q.split(|c: char| !c.is_alphanumeric())
            .filter(|x| !x.is_empty())
            .map(|x| x.to_lowercase().trim_end_matches('s').to_string())
            .collect::<BTreeSet<_>>()
    };
    let mut old = 0;
    let mut new = 0;
    for row in cases {
        for q in &row[1..] {
            let words = tokens(q);
            let mut ranked = Vec::new();
            for op in cat["operations"].as_array().unwrap() {
                let id = op["id"].as_str().unwrap();
                let score = tokens(id).intersection(&words).count() * 3
                    + tokens(op["tool"]["description"].as_str().unwrap())
                        .intersection(&words)
                        .count();
                if score > 0 {
                    ranked.push((score, id))
                }
            }
            ranked.sort_by_key(|h| std::cmp::Reverse(h.0));
            let before = ranked.first().map(|x| x.1).unwrap_or("");
            let result = search(&cat, q);
            let after = result["candidates"][0]["id"].as_str().unwrap_or("");
            old += usize::from(before == row[0]);
            new += usize::from(after == row[0]);
            println!("{q} | {} | {before} | {after}", row[0]);
        }
    }
    println!("old={old}/12 new={new}/12");
    assert_eq!(
        search(&cat, "issues.lookup")["candidates"][0]["id"],
        "issues.lookup"
    );
    assert_eq!(search(&cat, "zzzzzz")["matches"], 0);
}
