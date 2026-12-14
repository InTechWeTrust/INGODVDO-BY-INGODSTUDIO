// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! Reading GODO's answer. Local models wrap JSON in prose or code fences, so the first
//! balanced object in the text is taken.

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::{Map, Value};

/// One thing GODO wants the app to do: `{"op": "...", ...arguments}`.
#[derive(Clone, Debug, PartialEq, serde::Serialize, Deserialize)]
pub struct Step {
    pub op: String,
    #[serde(flatten)]
    pub args: Map<String, Value>,
}

impl Step {
    pub fn args_value(&self) -> Value {
        Value::Object(self.args.clone())
    }

    /// The step as one CLI request object.
    pub fn request(&self) -> Value {
        let mut all = self.args.clone();
        all.insert("op".into(), Value::String(self.op.clone()));
        Value::Object(all)
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Answer {
    pub message: String,
    pub actions: Vec<Step>,
    pub done: bool,
}

#[derive(Deserialize)]
struct Raw {
    #[serde(default, alias = "say", alias = "reply")]
    message: String,
    #[serde(default, alias = "steps", alias = "calls")]
    actions: Vec<Value>,
    #[serde(default)]
    done: bool,
}

pub fn parse(text: &str) -> Result<Answer> {
    let body = first_object(text).context("GODO's answer had no JSON object")?;
    let raw: Raw = serde_json::from_str(body).context("GODO's answer was not valid JSON")?;
    let mut actions = Vec::with_capacity(raw.actions.len());
    for item in raw.actions {
        let Value::Object(mut map) = item else {
            bail!("Each action must be an object with an \"op\"");
        };
        // Accept {"op":..,"args":{..}} and the other wrappers local models write (also as a JSON
        // string, the way tool calls carry "arguments"), as well as the flat form.
        for wrapper in ["args", "arguments", "argument", "params", "parameters", "input"] {
            let inner = match map.get(wrapper) {
                Some(Value::Object(inner)) => inner.clone(),
                Some(Value::String(text)) => match serde_json::from_str::<Value>(text) {
                    Ok(Value::Object(inner)) => inner,
                    _ => continue,
                },
                _ => continue,
            };
            map.remove(wrapper);
            for (k, v) in inner {
                map.entry(k).or_insert(v);
            }
        }
        let op = match map.remove("op").or_else(|| map.remove("tool")).or_else(|| map.remove("name")) {
            Some(Value::String(op)) if !op.trim().is_empty() => op.trim().to_owned(),
            _ => bail!("An action is missing its \"op\" name"),
        };
        actions.push(Step { op, args: map });
    }
    Ok(Answer {
        message: raw.message.trim().to_owned(),
        actions,
        done: raw.done,
    })
}

/// The first `{ ... }` whose braces balance, ignoring braces inside strings.
fn first_object(text: &str) -> Option<&str> {
    let start = text.find('{')?;
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (i, c) in text[start..].char_indices() {
        if in_string {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[start..start + i + 1]);
                }
            }
            _ => {}
        }
    }
    None
}
