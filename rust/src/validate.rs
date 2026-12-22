//! Say which limit an invalid argument broke. Messages quote only the schema,
//! never the argument, which can contain typed text.
use anyhow::{Result, anyhow};
use jsonschema::{ValidationError, Validator};
use serde_json::Value as V;

pub struct Arguments {
    schema: V,
    validator: Validator,
}

impl Arguments {
    pub fn new(schema: V) -> Result<Self> {
        let validator = jsonschema::validator_for(&schema).map_err(|e| anyhow!("{e}"))?;
        Ok(Self { schema, validator })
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
            format!(
                "unknown field, allowed: {}",
                list(known.keys().map(String::as_str))
            )
        }
        "oneOf" => return variant(expected, value),
        _ => return None,
    };
    Some((String::new(), text))
}

// Batch steps are chosen by action, so explain only the matching variant.
fn variant(variants: &V, step: &V) -> Option<(String, String)> {
    fn actions(v: &V) -> impl Iterator<Item = &str> {
        let rule = &v["properties"]["action"];
        rule["const"]
            .as_str()
            .into_iter()
            .chain(strings(&rule["enum"]))
    }
    let variants = variants.as_array()?;
    let action = step["action"].as_str().unwrap_or_default();
    let Some(schema) = variants.iter().find(|v| actions(v).any(|a| a == action)) else {
        let all = list(variants.iter().flat_map(actions));
        return Some(("/action".into(), format!("must be one of {all}")));
    };
    let validator = jsonschema::validator_for(schema).ok()?;
    let error = validator.validate(step).err()?;
    let (inner, text) = explain(schema, step, &error)?;
    Some((format!("{}{inner}", error.instance_path()), text))
}
