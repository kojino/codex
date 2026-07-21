use codex_app_server_protocol::DynamicToolCallOutputContentItem;
use codex_app_server_protocol::ThreadItem;
use codex_app_server_protocol::Turn;
use serde_json::Value as JsonValue;

const OMITTED_IMAGE: &str = "[inline tool image omitted from historical response]";
const OMITTED_AUDIO: &str = "[inline tool audio omitted from historical response]";
const OMITTED_RESOURCE: &str = "[inline tool resource omitted from historical response]";

/// Historical APIs must never replay inline tool media into JSON-RPC responses. Older rollouts may
/// predate persistence sanitization, and older clients can explicitly request the full item view.
pub(super) fn sanitize_history_turns(turns: &mut [Turn]) {
    for turn in turns {
        for item in &mut turn.items {
            sanitize_history_item(item);
        }
    }
}

pub(super) fn sanitize_history_item(item: &mut ThreadItem) {
    match item {
        ThreadItem::McpToolCall { result, .. } => {
            if let Some(result) = result.as_mut() {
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
        }
        ThreadItem::DynamicToolCall { content_items, .. } => {
            if let Some(content_items) = content_items.as_mut() {
                for item in content_items {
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
        }
        ThreadItem::ImageGeneration(item) => item.result.clear(),
        _ => {}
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
#[path = "thread_history_media_tests.rs"]
mod tests;
