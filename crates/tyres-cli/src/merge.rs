use std::collections::BTreeSet;

use serde_json::{Map, Value};

#[derive(Debug, Clone)]
pub struct MergeConflict {
    pub path: String,
    pub generated: Value,
    pub override_val: Value,
}

#[derive(Debug, Clone)]
pub struct MergeResult {
    pub value: Value,
    pub conflicts: Vec<MergeConflict>,
}

pub fn merge_record(generated: Option<&Value>, override_val: Option<&Value>) -> MergeResult {
    let mut conflicts = Vec::new();
    let value = walk(generated, override_val, "", &mut conflicts);
    MergeResult { value, conflicts }
}

fn walk(
    g: Option<&Value>,
    o: Option<&Value>,
    path: &str,
    conflicts: &mut Vec<MergeConflict>,
) -> Value {
    let Some(o_val) = o else {
        return g.cloned().unwrap_or(Value::Null);
    };
    let Some(g_val) = g else {
        return o_val.clone();
    };
    if g_val.is_null() {
        return o_val.clone();
    }
    if let (Some(g_obj), Some(o_obj)) = (g_val.as_object(), o_val.as_object()) {
        let mut keys = BTreeSet::new();
        for k in g_obj.keys() {
            keys.insert(k.as_str());
        }
        for k in o_obj.keys() {
            keys.insert(k.as_str());
        }
        let mut out = Map::new();
        for k in keys {
            let next_path = if path.is_empty() {
                k.to_string()
            } else {
                format!("{path}.{k}")
            };
            out.insert(
                k.to_string(),
                walk(g_obj.get(k), o_obj.get(k), &next_path, conflicts),
            );
        }
        return Value::Object(out);
    }
    let bookkeeping = path.starts_with("validation")
        || path.starts_with("provenance")
        || path.ends_with("retrievedAt");
    if !bookkeeping && g_val != o_val {
        conflicts.push(MergeConflict {
            path: path.to_string(),
            generated: g_val.clone(),
            override_val: o_val.clone(),
        });
    }
    o_val.clone()
}
