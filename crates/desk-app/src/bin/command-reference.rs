//! Writes the reference of all commands as Markdown to standard output.
//!
//! `cargo run -q -p desk-app --bin command-reference > docs/dev/commands.md`; CI fails if the committed page differs.
//! Names and descriptions come from [`Command::ALL`], arguments from the same schema the AI and MCP clients get.

use desk_core::command::Command;
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::fmt::Write;

const HEAD: &str = "# Commands

<!-- Generated from crates/desk-core/src/command.rs. Do not edit; run
     cargo run -q -p desk-app --bin command-reference > docs/dev/commands.md -->

Everything that can be done to a project, for people, AI runs, MCP clients and tests alike. There is no other way to change
one. How a command is sent is described in [protocol.md](protocol.md), how it is carried out in
[ARCHITECTURE.md](../ARCHITECTURE.md).

- **Undo**: whether undo takes the step back. Facts, such as a search that ran, stay.
- **AI**: whether AI runs and MCP clients may use it.
- **Reason**: whether an AI has to say why. For people a reason is always optional.
- Arguments marked *optional* can be left out; the present value then stays as it is, unless the text says otherwise.
- An `id` names an entity of the project: `s2` a spectrum, `p41` a peak, `a7` an atom, `l12` a correlation.
";

/// Short notation for the type a schema describes. Named types are linked and noted in `used`.
fn kind(schema: &Value, used: &mut BTreeSet<String>) -> String {
    if let Some(name) = schema.get("$ref").and_then(Value::as_str).and_then(|r| r.rsplit('/').next()) {
        if name == "Id" {
            return "id".into();
        }
        used.insert(name.to_owned());
        return format!("[{name}](#{})", name.to_lowercase());
    }
    if let Some(value) = schema.get("const") {
        return format!("`{value}`");
    }
    if let Some(values) = schema.get("enum").and_then(Value::as_array) {
        return values.iter().map(|v| format!("`{v}`")).collect::<Vec<_>>().join(", ");
    }
    if let Some(choices) = schema.get("anyOf").or_else(|| schema.get("oneOf")).and_then(Value::as_array) {
        let real = choices.iter().filter(|c| c.get("type").and_then(Value::as_str) != Some("null"));
        return real.map(|c| kind(c, used)).collect::<Vec<_>>().join(" or ");
    }
    let name = match schema.get("type") {
        Some(Value::String(name)) => name.as_str(),
        Some(Value::Array(names)) => names.iter().filter_map(Value::as_str).find(|n| *n != "null").unwrap_or("any"),
        _ => "any",
    };
    if name != "array" {
        return name.to_owned();
    }
    let parts = schema.get("prefixItems").and_then(Value::as_array);
    if let Some(parts) = parts {
        return format!("[{}]", parts.iter().map(|p| kind(p, used)).collect::<Vec<_>>().join(", "));
    }
    let item = schema.get("items").map_or_else(|| "any".into(), |i| kind(i, used));
    match schema.get("maxItems").and_then(Value::as_u64) {
        Some(n) if schema.get("minItems").and_then(Value::as_u64) == Some(n) => format!("{n} × {item}"),
        _ => format!("list of {item}"),
    }
}

fn text_of(schema: &Value) -> String {
    let text = schema.get("description").and_then(Value::as_str).unwrap_or_default();
    text.split_whitespace().collect::<Vec<_>>().join(" ").replace('|', "\\|")
}

fn fields(schema: &Value, used: &mut BTreeSet<String>, out: &mut String) {
    let none = Map::new();
    let properties = schema.get("properties").and_then(Value::as_object).unwrap_or(&none);
    if properties.is_empty() {
        return;
    }
    let required: Vec<&str> =
        schema.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    let described = properties.values().any(|p| !text_of(p).is_empty());
    out.push_str(if described { "\n| Name | Type | |\n|---|---|---|\n" } else { "\n| Name | Type |\n|---|---|\n" });
    for (name, property) in properties {
        let optional = if required.contains(&name.as_str()) { "" } else { ", *optional*" };
        let _ = write!(out, "| `{name}` | {}{optional} |", kind(property, used));
        if described {
            let _ = write!(out, " {} |", text_of(property));
        }
        out.push('\n');
    }
}

/// One of the named types: a list of values, a choice between shapes, or a set of fields.
fn definition(name: &str, schema: &Value, used: &mut BTreeSet<String>) -> String {
    let mut out = format!("\n### {name}\n");
    let text = text_of(schema);
    if !text.is_empty() {
        let _ = write!(out, "\n{text}\n");
    }
    let choices = schema.get("oneOf").or_else(|| schema.get("anyOf")).and_then(Value::as_array);
    let plain = |c: &Value| c.get("properties").is_none();
    match choices {
        Some(choices) if choices.iter().all(plain) => {
            out.push('\n');
            for choice in choices {
                let text = text_of(choice);
                let _ = writeln!(
                    out,
                    "- {}{}",
                    kind(choice, used),
                    if text.is_empty() { text } else { format!(": {text}") }
                );
            }
        }
        Some(choices) => {
            for (n, choice) in choices.iter().enumerate() {
                let text = text_of(choice);
                let _ = write!(
                    out,
                    "\n{}{}{text}\n",
                    if n == 0 { "Either" } else { "or" },
                    if text.is_empty() { "" } else { ": " }
                );
                fields(choice, used, &mut out);
                if plain(choice) {
                    let _ = write!(out, "\n- {}\n", kind(choice, used));
                }
            }
        }
        None if schema.get("properties").is_some() => fields(schema, used, &mut out),
        None => {
            let _ = write!(out, "\n{}\n", kind(schema, used));
        }
    }
    out
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let schema = schemars::schema_for!(Command).to_value();
    let variants =
        schema.get("oneOf").and_then(Value::as_array).ok_or("the schema of the commands has another shape")?;
    let mut used = BTreeSet::new();
    let mut out = HEAD.to_owned();
    let mut area = "";
    let yes = |b: bool| if b { "yes" } else { "no" };
    for (name, text, spec) in Command::ALL {
        let of = name.split('.').next().unwrap_or(name);
        if of != area {
            area = of;
            let _ = write!(out, "\n## {area}\n");
        }
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let _ = write!(out, "\n### {name}\n\n{text}\n\n");
        let _ = writeln!(out, "Undo: {}. AI: {}. Reason: {}.", yes(spec.undoable), yes(spec.ai), yes(spec.why));
        let variant = variants
            .iter()
            .find(|v| v.pointer("/properties/cmd/const").and_then(Value::as_str) == Some(name))
            .ok_or_else(|| format!("no schema for {name}"))?;
        if let Some(arguments) = variant.pointer("/properties/args") {
            fields(arguments, &mut used, &mut out);
        }
    }

    out.push_str("\n## Types\n");
    let all = schema.get("$defs").and_then(Value::as_object).ok_or("the schema has no definitions")?;
    let mut written = BTreeSet::new();
    // A type may use others that no command names itself.
    while let Some(name) = used.iter().find(|n| !written.contains(*n)).cloned() {
        let of = all.get(&name).ok_or_else(|| format!("no definition of {name}"))?;
        out.push_str(&definition(&name, of, &mut used));
        written.insert(name);
    }
    print!("{out}");
    Ok(())
}
