use super::*;
pub fn schema(name: &str) -> V {
    let string = json!({"type":"string"});
    let flag = json!({"type":"boolean"});
    let int = json!({"type":"integer","minimum":0});
    let pair = json!({"type":"array","minItems":2,"maxItems":2,"items":string});
    let view = json!({"type":"object","additionalProperties":false,"properties":{
"pointer":string,"expect":int,"unique":string,"range":{"type":"array","prefixItems":[string,{"type":"integer"},{"type":"integer"}],"minItems":3,"maxItems":3},"filter":{"type":"array","prefixItems":[string,{}],"minItems":2,"maxItems":2},"sort":string,"descending":flag,"distinct":string,"fields":{"type":"array","items":string,"maxItems":64},"limit":int,"aggregate":{"type":"string","pattern":"^(count|sum:.+)$"}}});
    let mut props = json!({"id":string,"revision":string,"args":{"type":"object"},"view":view});
    match name {
        "call" => {
            props["compact"] = flag;
            json!({"type":"object","properties":props,"required":["id"],"additionalProperties":false,"examples":[{"id":"example.scores","view":{"sort":"score","descending":true,"limit":5}}]})
        }
        "run" => {
            props["bindings"] = json!({"type":"object","additionalProperties":{"type":"array","minItems":2,"maxItems":2,"prefixItems":[int,string]}});
            json!({"type":"object","additionalProperties":false,"properties":{
"mode":{"enum":["execute","preview","start","status","part","result","resume","cancel","slice","evidence"]},"execution":string,"index":int,"cursor":int,"size":int,"confirm_repeat":flag,"compact":flag,"serial":flag,
"calls":{"type":"array","minItems":1,"maxItems":20,"items":{"type":"object","properties":props,"required":["id"],"additionalProperties":false}},
"group":{"type":"object","additionalProperties":false,"properties":{"key":string,"sum":string,"filter":{"type":"array","prefixItems":[string,{}],"minItems":2,"maxItems":2},"limit":{"type":"integer","minimum":1,"maximum":128},"materialize":flag},"required":["key","sum","limit"]},"join":pair,"combine":view,"pages":{"type":"object","properties":{"offset":string,"total":int,"size":int},"required":["offset","total","size"],"additionalProperties":false}},
"anyOf":[{"required":["calls"]},{"required":["mode","execution"]}],"examples":[{"mode":"preview","calls":[{"id":"example.scores"}]},{"mode":"status","execution":"ID"}]})
        }
        _ => {
            let field = if name == "search" { "query" } else { "id" };
            json!({"type":"object","properties":{(field):string},"required":[field],"additionalProperties":false})
        }
    }
}
