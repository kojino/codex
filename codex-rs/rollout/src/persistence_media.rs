use codex_extension_items::ExtensionItem;
use codex_protocol::dynamic_tools::DynamicToolCallOutputContentItem;
use codex_protocol::items::TurnItem;
use codex_protocol::mcp::CallToolResult;
use codex_protocol::models::FunctionCallOutputContentItem;
use codex_protocol::models::ResponseItem;
use codex_protocol::protocol::EventMsg;
use codex_protocol::protocol::RolloutItem;
use serde_json::Value as JsonValue;

const OMITTED_IMAGE: &str = "[inline tool image omitted from persisted history]";
const OMITTED_AUDIO: &str = "[inline tool audio omitted from persisted history]";
const OMITTED_RESOURCE: &str = "[inline tool resource omitted from persisted history]";

/// Keeps transient tool media available to the live model and connected clients without
/// duplicating base64 payloads into rollout JSONL. Historical tool text and remote media URLs are
/// preserved. This is intentionally applied only at the persistence boundary.
pub(crate) fn sanitize_rollout_item_for_persistence(item: &mut RolloutItem) {
    match item {
        RolloutItem::ResponseItem(item) => sanitize_response_item(item),
        RolloutItem::Compacted(item) => {
            if let Some(items) = item.replacement_history.as_mut() {
                for item in items {
                    sanitize_response_item(item);
                }
            }
        }
        RolloutItem::EventMsg(event) => sanitize_event(event),
        RolloutItem::SessionMeta(_)
        | RolloutItem::InterAgentCommunication(_)
        | RolloutItem::InterAgentCommunicationMetadata { .. }
        | RolloutItem::TurnContext(_)
        | RolloutItem::WorldState(_) => {}
    }
}

fn sanitize_response_item(item: &mut ResponseItem) {
    match item {
        ResponseItem::FunctionCallOutput { output, .. }
        | ResponseItem::CustomToolCallOutput { output, .. } => {
            if let Some(items) = output.content_items_mut() {
                sanitize_function_output_content_items(items);
            }
        }
        ResponseItem::ImageGenerationCall { result, .. } => result.clear(),
        _ => {}
    }
}

fn sanitize_event(event: &mut EventMsg) {
    match event {
        EventMsg::ItemCompleted(event) => sanitize_turn_item(&mut event.item),
        EventMsg::McpToolCallEnd(event) => {
            if let Ok(result) = &mut event.result {
                sanitize_call_tool_result(result);
            }
        }
        EventMsg::DynamicToolCallResponse(event) => {
            sanitize_dynamic_content_items(&mut event.content_items);
        }
        EventMsg::ImageGenerationEnd(event) => event.result.clear(),
        EventMsg::RawResponseItem(event) => sanitize_response_item(&mut event.item),
        _ => {}
    }
}

fn sanitize_turn_item(item: &mut TurnItem) {
    match item {
        TurnItem::McpToolCall(item) => {
            if let Some(result) = item.result.as_mut() {
                sanitize_call_tool_result(result);
            }
        }
        TurnItem::DynamicToolCall(item) => {
            if let Some(items) = item.content_items.as_mut() {
                sanitize_dynamic_content_items(items);
            }
        }
        TurnItem::Extension(ExtensionItem::ImageGeneration(item)) => item.result.clear(),
        TurnItem::ImageGeneration(item) => item.result.clear(),
        _ => {}
    }
}

fn sanitize_function_output_content_items(items: &mut [FunctionCallOutputContentItem]) {
    for item in items {
        let marker = match item {
            FunctionCallOutputContentItem::InputImage { image_url, .. }
                if is_inline_image_url(image_url) =>
            {
                Some(OMITTED_IMAGE)
            }
            FunctionCallOutputContentItem::InputAudio { audio_url }
                if is_inline_audio_url(audio_url) =>
            {
                Some(OMITTED_AUDIO)
            }
            _ => None,
        };
        if let Some(marker) = marker {
            *item = FunctionCallOutputContentItem::InputText {
                text: marker.to_string(),
            };
        }
    }
}

fn sanitize_call_tool_result(result: &mut CallToolResult) {
    for block in &mut result.content {
        sanitize_json_inline_media(block);
    }
    if let Some(structured_content) = result.structured_content.as_mut() {
        sanitize_json_inline_media(structured_content);
    }
    if let Some(meta) = result.meta.as_mut() {
        sanitize_json_inline_media(meta);
    }
}

fn sanitize_dynamic_content_items(items: &mut [DynamicToolCallOutputContentItem]) {
    for item in items {
        let marker = match item {
            DynamicToolCallOutputContentItem::InputImage { image_url }
                if is_inline_image_url(image_url) =>
            {
                Some(OMITTED_IMAGE)
            }
            DynamicToolCallOutputContentItem::InputAudio { audio_url }
                if is_inline_audio_url(audio_url) =>
            {
                Some(OMITTED_AUDIO)
            }
            _ => None,
        };
        if let Some(marker) = marker {
            *item = DynamicToolCallOutputContentItem::InputText {
                text: marker.to_string(),
            };
        }
    }
}

fn sanitize_json_inline_media(value: &mut JsonValue) {
    let replacement = match value {
        JsonValue::String(value) if is_inline_image_url(value) => Some(OMITTED_IMAGE),
        JsonValue::String(value) if is_inline_audio_url(value) => Some(OMITTED_AUDIO),
        JsonValue::Object(object) => {
            object
                .get("type")
                .and_then(JsonValue::as_str)
                .and_then(|kind| match kind {
                    "image" if object.get("data").is_some_and(JsonValue::is_string) => {
                        Some(OMITTED_IMAGE)
                    }
                    "audio" if object.get("data").is_some_and(JsonValue::is_string) => {
                        Some(OMITTED_AUDIO)
                    }
                    "resource"
                        if object
                            .get("resource")
                            .and_then(JsonValue::as_object)
                            .and_then(|resource| resource.get("blob"))
                            .is_some_and(JsonValue::is_string) =>
                    {
                        Some(OMITTED_RESOURCE)
                    }
                    _ => None,
                })
        }
        _ => None,
    };
    if let Some(marker) = replacement {
        *value = serde_json::json!({
            "type": "text",
            "text": marker,
        });
        return;
    }

    match value {
        JsonValue::Array(values) => {
            for value in values {
                sanitize_json_inline_media(value);
            }
        }
        JsonValue::Object(object) => {
            for value in object.values_mut() {
                sanitize_json_inline_media(value);
            }
        }
        JsonValue::Null | JsonValue::Bool(_) | JsonValue::Number(_) | JsonValue::String(_) => {}
    }
}

fn is_inline_image_url(value: &str) -> bool {
    value.starts_with("data:image/")
}

fn is_inline_audio_url(value: &str) -> bool {
    value.starts_with("data:audio/")
}

#[cfg(test)]
#[path = "persistence_media_tests.rs"]
mod tests;
