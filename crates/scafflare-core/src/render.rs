use std::collections::BTreeMap;
use std::path::PathBuf;

use minijinja::{Environment, UndefinedBehavior};
use serde_json::{Map, Value};

use crate::error::{Result, ScafflareError};
use crate::recipe::{evaluate_condition, FileStrategy};
use crate::resolver::Resolution;

#[derive(Debug, Clone)]
pub struct RenderedFile {
    pub recipe: String,
    pub destination: PathBuf,
    pub strategy: FileStrategy,
    pub contents: Vec<u8>,
}

pub fn build_context(
    resolution: &Resolution,
    supplied: &BTreeMap<String, Value>,
) -> BTreeMap<String, Value> {
    let mut variables = supplied.clone();
    for recipe in &resolution.recipes {
        for (key, value) in &recipe.document.variables {
            variables
                .entry(key.clone())
                .or_insert_with(|| value.clone());
        }
    }
    for recipe in &resolution.recipes {
        for (key, value) in &recipe.document.metadata.activation_variables {
            variables.insert(key.clone(), value.clone());
        }
    }
    variables
}

pub fn render_resolution(
    resolution: &Resolution,
    variables: &BTreeMap<String, Value>,
) -> Result<Vec<RenderedFile>> {
    let context = Value::Object(Map::from_iter(variables.clone()));
    let mut files = Vec::new();

    for recipe in &resolution.recipes {
        let recipe_name = &recipe.document.metadata.name;
        for spec in &recipe.document.files {
            if !evaluate_condition(spec.when.as_deref(), variables)? {
                continue;
            }
            let template = recipe.templates.get(&spec.source).ok_or_else(|| {
                ScafflareError::InvalidRecipe {
                    recipe: recipe_name.clone(),
                    reason: format!("template `{}` is referenced but missing", spec.source),
                }
            })?;
            let template =
                std::str::from_utf8(template).map_err(|error| ScafflareError::Render {
                    recipe: recipe_name.clone(),
                    file: spec.source.clone(),
                    reason: format!("template is not UTF-8: {error}"),
                })?;
            let contents = render_template(recipe_name, &spec.source, template, &context)?;
            files.push(RenderedFile {
                recipe: recipe_name.clone(),
                destination: PathBuf::from(&spec.destination),
                strategy: spec.strategy.clone(),
                contents: contents.into_bytes(),
            });
        }
    }
    files.sort_by(|left, right| {
        left.destination
            .cmp(&right.destination)
            .then(left.recipe.cmp(&right.recipe))
    });
    Ok(files)
}

fn to_minijinja(value: &Value) -> minijinja::Value {
    match value {
        Value::Null => minijinja::Value::from(()),
        Value::Bool(flag) => minijinja::Value::from(*flag),
        Value::Number(number) => {
            if let Some(int) = number.as_i64() {
                minijinja::Value::from(int)
            } else if let Some(uint) = number.as_u64() {
                minijinja::Value::from(uint)
            } else {
                minijinja::Value::from(number.as_f64().unwrap_or_default())
            }
        }
        Value::String(text) => minijinja::Value::from(text.as_str()),
        Value::Array(items) => {
            minijinja::Value::from(items.iter().map(to_minijinja).collect::<Vec<_>>())
        }
        Value::Object(map) => {
            minijinja::Value::from_pairs(map.iter().map(|(k, v)| (k.as_str(), to_minijinja(v))))
        }
    }
}

fn render_template(recipe: &str, source: &str, template: &str, context: &Value) -> Result<String> {
    let mut environment = Environment::new();
    environment.set_undefined_behavior(UndefinedBehavior::Strict);
    environment
        .render_str(template, to_minijinja(context))
        .map_err(|error| ScafflareError::Render {
            recipe: recipe.to_owned(),
            file: source.to_owned(),
            reason: error.to_string(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_renderer_reports_missing_variable() {
        let result = render_template("test", "file", "{{ missing }}", &Value::Null);
        assert!(matches!(result, Err(ScafflareError::Render { .. })));
    }

    #[test]
    fn renders_all_json_value_types_with_minijinja_3() {
        let ctx = serde_json::json!({
            "name": "scafflare",
            "count": 3,
            "ratio": 1.5,
            "enabled": true,
            "tags": ["rust", "cli"],
            "nested": { "ok": "yes" }
        });
        let rendered = render_template(
            "test",
            "file",
            "{{ name }}-{{ count }}-{{ ratio }}-{{ enabled }}-{{ tags|join(',') }}-{{ nested.ok }}",
            &ctx,
        )
        .unwrap();
        assert_eq!(rendered, "scafflare-3-1.5-True-rust,cli-yes");
    }
}
