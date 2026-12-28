//! Read arguments the way they were meant, and say which limit an invalid one
//! broke. Messages quote only the schema, never the argument, which can contain
//! typed text.
use anyhow::{Result, anyhow};
use jsonschema::{ValidationError, Validator};
use serde_json::{Value as V, json};

pub struct Arguments {
    schema: V,
    validator: Validator,
}

impl Arguments {
    pub fn new(schema: V) -> Result<Self> {
        let validator = jsonschema::validator_for(&schema).map_err(|e| anyhow!("{e}"))?;
        Ok(Self { schema, validator })
    }

    /// Small models often send "100" for 100, or null for an option they skip.
    /// Accept that where only one reading is possible.
    pub fn tidy(&self, args: &mut V) {
        tidy(&self.schema, args);
    }

    /// The path of the first invalid argument and what the schema expects there.
    pub fn problem(&self, args: &V) -> Option<String> {
        let error = self.validator.validate(args).err()?;
        let path = error.instance_path().to_string();
        Some(match explain(&self.schema, args, &error) {
            Some((inner, text)) => format!("/arguments{path}{inner}: {text}"),
            None => format!("/arguments{path}"),
        })
    }
}

fn list<'a>(names: impl Iterator<Item = &'a str>) -> String {
    names.collect::<Vec<_>>().join(", ")
}
fn strings(v: &V) -> impl Iterator<Item = &str> {
    v.as_array().into_iter().flatten().filter_map(V::as_str)
}

fn tidy(schema: &V, value: &mut V) {
    if let Some(variants) = schema["oneOf"].as_array() {
        if let Some(schema) = matching(variants, value) {
            tidy(schema, value);
        }
        return;
    }
    let any = |t: &str| {
        let mut options = schema["anyOf"].as_array().into_iter().flatten();
        options.any(|o| o["type"] == t)
    };
    let text = value.as_str().map(str::trim);
    let read = match schema["type"].as_str() {
        Some("integer") => whole(value),
        None if any("integer") => whole(value),
        Some("number") => whole(value).or_else(|| Some(text?.parse::<f64>().ok()?.into())),
        Some("boolean") => {
            text.and_then(|t| Some(t.to_ascii_lowercase().parse::<bool>().ok()?.into()))
        }
        // A window ID looks like a number.
        Some("string") if value.is_i64() || value.is_u64() => Some(value.to_string().into()),
        Some("object") => text
            .and_then(|t| serde_json::from_str(t).ok())
            .filter(V::is_object),
        Some("array") => text.and_then(|t| {
            let list = serde_json::from_str(t).ok().filter(V::is_array);
            list.or_else(|| (schema["items"]["type"] == "string").then(|| json!([t])))
        }),
        _ => None,
    };
    // A number too large for JSON would turn into null.
    if let Some(read) = read.filter(|v| !v.is_null()) {
        *value = read;
    }
    if let (Some(fields), Some(known)) = (value.as_object_mut(), schema["properties"].as_object()) {
        fields.retain(|name, v| !v.is_null() || !known.contains_key(name));
        for (name, v) in fields {
            tidy(&schema["properties"][name.as_str()], v);
        }
    } else if let Some(items) = value.as_array_mut() {
        items.iter_mut().for_each(|v| tidy(&schema["items"], v));
    }
}

fn whole(value: &V) -> Option<V> {
    let number = match value.as_str() {
        Some(text) => text.trim().parse::<i64>().ok(),
        None => value
            .as_f64()
            .filter(|n| value.is_f64() && n.fract() == 0.0 && n.abs() < 1e15)
            .map(|n| n as i64),
    };
    number.map(V::from)
}

// The range of one keyword pair, such as minimum and maximum.
fn range(rule: &V, low: &str, high: &str) -> String {
    match (rule.get(low), rule.get(high)) {
        (Some(a), Some(b)) => format!("from {a} to {b}"),
        (Some(a), None) => format!("at least {a}"),
        (_, b) => format!("at most {}", b.unwrap_or(&V::Null)),
    }
}

fn explain(schema: &V, args: &V, error: &ValidationError) -> Option<(String, String)> {
    let path = error.schema_path().to_string();
    let (parent, keyword) = path.rsplit_once('/')?;
    let rule = schema.pointer(parent)?;
    let value = args.pointer(&error.instance_path().to_string())?;
    let expected = &rule[keyword];
    let text = match keyword {
        "minimum" | "maximum" => format!("must be {}", range(rule, "minimum", "maximum")),
        "minLength" | "maxLength" => {
            format!("length must be {}", range(rule, "minLength", "maxLength"))
        }
        "minItems" | "maxItems" => {
            format!("item count must be {}", range(rule, "minItems", "maxItems"))
        }
        "type" => format!("must be of type {}", expected.as_str()?),
        "enum" => format!("must be one of {}", list(strings(expected))),
        "required" => {
            let missing = strings(expected).filter(|k| value.get(*k).is_none());
            format!("missing {}", list(missing))
        }
        "additionalProperties" => {
            let known = rule["properties"].as_object()?;
            let allowed = list(known.keys().map(String::as_str));
            // Name the field only if the schema has it one level down.
            let misplaced = value.as_object()?.keys().find_map(|name| {
                let inside = |(_, s): &(&String, &V)| !s["properties"][name.as_str()].is_null();
                let (parent, _) = known.iter().find(inside)?;
                (!known.contains_key(name)).then(|| format!("{name} belongs inside {parent}"))
            });
            match misplaced {
                Some(hint) => format!("{hint}, allowed here: {allowed}"),
                None => format!("unknown field, allowed: {allowed}"),
            }
        }
        "oneOf" => return variant(expected, value),
        "anyOf" => {
            let options = expected.as_array()?.iter().map(|o| match &o["const"] {
                V::Null => format!("of type {}", o["type"].as_str().unwrap_or("?")),
                constant => constant.to_string(),
            });
            format!("must be {}", options.collect::<Vec<_>>().join(" or "))
        }
        _ => return None,
    };
    Some((String::new(), text))
}

fn actions(v: &V) -> impl Iterator<Item = &str> {
    let rule = &v["properties"]["action"];
    rule["const"]
        .as_str()
        .into_iter()
        .chain(strings(&rule["enum"]))
}

fn matching<'a>(variants: &'a [V], step: &V) -> Option<&'a V> {
    let action = step["action"].as_str().unwrap_or_default();
    variants.iter().find(|v| actions(v).any(|a| a == action))
}

// Batch steps are chosen by action, so explain only the matching variant.
fn variant(variants: &V, step: &V) -> Option<(String, String)> {
    let variants = variants.as_array()?;
    let Some(schema) = matching(variants, step) else {
        let all = list(variants.iter().flat_map(actions));
        return Some(("/action".into(), format!("must be one of {all}")));
    };
    let validator = jsonschema::validator_for(schema).ok()?;
    let error = validator.validate(step).err()?;
    let (inner, text) = explain(schema, step, &error)?;
    Some((format!("{}{inner}", error.instance_path()), text))
}
