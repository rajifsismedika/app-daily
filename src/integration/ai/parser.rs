//! Parser for AI-generated task proposals.

use crate::integration::ai::dto::ProposedTask;
use crate::integration::ai::prompt::{MAX_TASKS, VALID_PRIORITY_CODES, VALID_SEVERITY_CODES, VALID_TYPE_CODES};
use laravel::Error;
use laravel::Result;
use std::collections::HashSet;

/// Product/module reference for validation.
#[derive(Debug, Clone)]
pub struct ProductModuleRef {
    pub product_code: String,
    pub module_code: String,
}

/// Parse and validate AI response into ProposedTask list.
pub fn parse_ai_tasks(
    raw_response: &str,
    allowed_products: &[String],
    allowed_modules: &[ProductModuleRef],
    allowed_assignees: &[String],
) -> Result<Vec<ProposedTask>> {
    // Extract JSON array from response (strip code fences, find outermost array)
    let json_str = extract_json_array(raw_response)?;

    // Parse as JSON array
    let mut tasks: Vec<serde_json::Value> =
        serde_json::from_str(&json_str).map_err(|e| Error::msg(format!("Failed to parse AI response as JSON: {e}")))?;

    // Validate and convert each task
    let allowed_products_set: HashSet<_> = allowed_products.iter().cloned().collect();
    let allowed_modules_set: HashSet<_> = allowed_modules
        .iter()
        .map(|m| (m.product_code.clone(), m.module_code.clone()))
        .collect();
    let allowed_assignees_set: HashSet<_> = allowed_assignees.iter().cloned().collect();

    let mut valid_tasks = Vec::new();
    for (idx, task) in tasks.drain(..).enumerate() {
        if valid_tasks.len() >= MAX_TASKS {
            break;
        }

        if let Ok(proposed) = validate_and_convert_task(
            &task,
            &allowed_products_set,
            &allowed_modules_set,
            &allowed_assignees_set,
            idx,
        ) {
            valid_tasks.push(proposed);
        }
        // Silently skip invalid tasks (per tolerant parsing requirement)
    }

    Ok(valid_tasks)
}

/// Extract JSON array from response, handling code fences and extra text.
fn extract_json_array(response: &str) -> Result<String> {
    let trimmed = response.trim();

    // If already starts with [ and ends with ], try direct parse
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        return Ok(trimmed.to_string());
    }

    // Try to find code fence with json or no language
    if let Some(start) = trimmed.find("```") {
        let after_fence = &trimmed[start + 3..];
        // Find language specifier end (newline)
        let content_start = if let Some(nl) = after_fence.find('\n') {
            start + 3 + nl + 1
        } else {
            start + 3
        };

        let fenced = trimmed[content_start..]
            .find("```")
            .map(|end| trimmed[content_start..content_start + end].trim());
        if let Some(candidate) = fenced
            && candidate.starts_with('[')
            && candidate.ends_with(']')
        {
            return Ok(candidate.to_string());
        }
    }

    // Fallback: find first [ and last ]
    if let (Some(first), Some(last)) = (trimmed.find('['), trimmed.rfind(']'))
        && first < last
    {
        let candidate = &trimmed[first..=last];
        // Quick validation - must be valid JSON array
        if serde_json::from_str::<Vec<serde_json::Value>>(candidate).is_ok() {
            return Ok(candidate.to_string());
        }
    }

    // Fallback: some providers wrap the array in an object (e.g. {"tasks": [...]})
    // even when the prompt asks for a bare array. Pull the first array out of it.
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let Some(arr) = value.as_array() {
            return Ok(serde_json::Value::Array(arr.clone()).to_string());
        }
        if let Some(obj) = value.as_object()
            && let Some(arr) = obj.values().find(|v| v.is_array())
        {
            return Ok(arr.to_string());
        }
    }

    // Fallback: response might be truncated (no closing ]). Try to parse as many
    // complete objects as we can from the partial array.
    if trimmed.starts_with('[') {
        // Find complete objects by counting braces
        let mut depth = 0;
        let mut in_string = false;
        let mut escape_next = false;
        let mut last_valid_end = 0;

        for (i, ch) in trimmed.char_indices() {
            if escape_next {
                escape_next = false;
                continue;
            }
            match ch {
                '\\' if in_string => escape_next = true,
                '"' => in_string = !in_string,
                '{' if !in_string => depth += 1,
                '}' if !in_string => {
                    depth -= 1;
                    if depth == 0 {
                        last_valid_end = i + 1;
                    }
                }
                _ => {}
            }
        }

        if last_valid_end > 1 {
            // Reconstruct a valid array with the complete objects we found
            let partial = &trimmed[..last_valid_end];
            let candidate = format!("{partial}]");
            if serde_json::from_str::<Vec<serde_json::Value>>(&candidate).is_ok() {
                return Ok(candidate);
            }
        }
    }

    let preview: String = trimmed.chars().take(280).collect();
    Err(Error::msg(format!(
        "No valid JSON array found in AI response. Response started with: {preview}"
    )))
}

/// Validate a single task object and convert to ProposedTask.
fn validate_and_convert_task(
    task: &serde_json::Value,
    allowed_products: &HashSet<String>,
    allowed_modules: &HashSet<(String, String)>,
    allowed_assignees: &HashSet<String>,
    index: usize,
) -> Result<ProposedTask> {
    let obj = task.as_object().ok_or_else(|| Error::msg("Task is not an object"))?;

    // Required string fields
    let title = get_required_string(obj, "title")?;
    let description = get_required_string(obj, "description")?;
    let product_code = get_required_string(obj, "product_code")?;
    let module_code = get_required_string(obj, "module_code")?;
    let type_code = get_required_string(obj, "type_code")?;
    let severity_code = get_required_string(obj, "severity_code")?;
    let priority_code = get_required_string(obj, "priority_code")?;

    // Validate against whitelists
    if !VALID_TYPE_CODES.contains(&type_code.as_str()) {
        return Err(Error::msg(format!(
            "Invalid type_code '{}' at index {}",
            type_code, index
        )));
    }
    if !VALID_SEVERITY_CODES.contains(&severity_code.as_str()) {
        return Err(Error::msg(format!(
            "Invalid severity_code '{}' at index {}",
            severity_code, index
        )));
    }
    if !VALID_PRIORITY_CODES.contains(&priority_code.as_str()) {
        return Err(Error::msg(format!(
            "Invalid priority_code '{}' at index {}",
            priority_code, index
        )));
    }

    // Validate product_code exists in allowed list
    if !allowed_products.contains(&product_code) {
        return Err(Error::msg(format!(
            "Unknown product_code '{}' at index {}",
            product_code, index
        )));
    }

    // Validate module_code exists for this product
    if !allowed_modules.contains(&(product_code.clone(), module_code.clone())) {
        return Err(Error::msg(format!(
            "Unknown module_code '{}' for product '{}' at index {}",
            module_code, product_code, index
        )));
    }

    // Optional estimated_hours
    let estimated_hours = obj
        .get("estimated_hours")
        .and_then(|v| v.as_f64())
        .map(|h| h as f32)
        .filter(|&h| (0.5..=40.0).contains(&h));

    // Optional assignee: only a mirrored TaskMgr user id is kept.
    let assignee_user_id = obj
        .get("assignee_user_id")
        .or_else(|| obj.get("assigneeUserID"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|id| !id.is_empty() && allowed_assignees.contains(*id))
        .map(|id| id.to_string());

    // Validate title length
    if title.len() > 120 {
        return Err(Error::msg(format!("Title too long (>120 chars) at index {}", index)));
    }

    Ok(ProposedTask {
        title,
        description,
        product_code,
        module_code,
        type_code,
        severity_code,
        priority_code,
        estimated_hours,
        lead_estimate_hours: None,
        assignee_user_id,
    })
}

fn get_required_string(obj: &serde_json::Map<String, serde_json::Value>, key: &str) -> Result<String> {
    obj.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| Error::msg(format!("Missing or invalid '{}'", key)))
}
