use super::*;
use codex_protocol::models::FunctionCallOutputBody;
use codex_protocol::models::FunctionCallOutputPayload;
use pretty_assertions::assert_eq;

#[test]
fn omits_inline_media_from_persisted_function_output_but_keeps_remote_images() {
    let item = RolloutItem::ResponseItem(ResponseItem::FunctionCallOutput {
        id: None,
        call_id: "call-1".to_string(),
        output: FunctionCallOutputPayload::from_content_items(vec![
            FunctionCallOutputContentItem::InputText {
                text: "kept".to_string(),
            },
            FunctionCallOutputContentItem::InputImage {
                image_url: "data:image/png;base64,AAAA".to_string(),
                detail: None,
            },
            FunctionCallOutputContentItem::InputAudio {
                audio_url: "data:audio/wav;base64,BBBB".to_string(),
            },
            FunctionCallOutputContentItem::InputImage {
                image_url: "https://example.com/image.png".to_string(),
                detail: None,
            },
        ]),
        internal_chat_message_metadata_passthrough: None,
    });

    let persisted = crate::policy::persisted_rollout_items(
        std::slice::from_ref(&item),
        codex_protocol::protocol::ThreadHistoryMode::Legacy,
    );

    let RolloutItem::ResponseItem(ResponseItem::FunctionCallOutput {
        output: original_output,
        ..
    }) = &item
    else {
        panic!("expected original function output");
    };
    assert!(matches!(
        original_output.content_items(),
        Some(items) if matches!(items[1], FunctionCallOutputContentItem::InputImage { .. })
    ));

    let [RolloutItem::ResponseItem(ResponseItem::FunctionCallOutput { output, .. })] =
        persisted.as_slice()
    else {
        panic!("expected function output");
    };
    assert_eq!(
        output.body,
        FunctionCallOutputBody::ContentItems(vec![
            FunctionCallOutputContentItem::InputText {
                text: "kept".to_string(),
            },
            FunctionCallOutputContentItem::InputText {
                text: OMITTED_IMAGE.to_string(),
            },
            FunctionCallOutputContentItem::InputText {
                text: OMITTED_AUDIO.to_string(),
            },
            FunctionCallOutputContentItem::InputImage {
                image_url: "https://example.com/image.png".to_string(),
                detail: None,
            },
        ])
    );
}

#[test]
fn omits_inline_media_from_persisted_mcp_events_and_nested_metadata() {
    let mut item = RolloutItem::EventMsg(EventMsg::McpToolCallEnd(
        codex_protocol::protocol::McpToolCallEndEvent {
            call_id: "call-1".to_string(),
            invocation: codex_protocol::protocol::McpInvocation {
                server: "computer".to_string(),
                tool: "click".to_string(),
                arguments: None,
            },
            connector_id: None,
            mcp_app_resource_uri: None,
            link_id: None,
            app_name: None,
            action_name: None,
            plugin_id: None,
            duration: std::time::Duration::from_millis(1),
            result: Ok(CallToolResult {
                content: vec![
                    serde_json::json!({
                        "type": "image",
                        "data": "AAAA",
                        "mimeType": "image/png",
                    }),
                    serde_json::json!({
                        "type": "resource",
                        "resource": {
                            "uri": "file:///tmp/report.pdf",
                            "mimeType": "application/pdf",
                            "blob": "DDDD",
                        },
                    }),
                ],
                structured_content: Some(serde_json::json!({
                    "preview": "data:image/png;base64,BBBB",
                    "label": "kept",
                })),
                is_error: Some(false),
                meta: Some(serde_json::json!({
                    "recording": "data:audio/wav;base64,CCCC",
                })),
            }),
        },
    ));

    sanitize_rollout_item_for_persistence(&mut item);

    let RolloutItem::EventMsg(EventMsg::McpToolCallEnd(event)) = item else {
        panic!("expected MCP completion event");
    };
    let result = event.result.expect("expected successful result");
    assert_eq!(
        result,
        CallToolResult {
            content: vec![
                serde_json::json!({
                    "type": "text",
                    "text": OMITTED_IMAGE,
                }),
                serde_json::json!({
                    "type": "text",
                    "text": OMITTED_RESOURCE,
                }),
            ],
            structured_content: Some(serde_json::json!({
                "preview": {
                    "type": "text",
                    "text": OMITTED_IMAGE,
                },
                "label": "kept",
            })),
            is_error: Some(false),
            meta: Some(serde_json::json!({
                "recording": {
                    "type": "text",
                    "text": OMITTED_AUDIO,
                },
            })),
        }
    );
}

#[test]
fn omits_image_generation_bytes_at_the_persistence_policy_boundary() {
    let item = RolloutItem::ResponseItem(ResponseItem::ImageGenerationCall {
        id: None,
        status: "completed".to_string(),
        revised_prompt: Some("A blue square".to_string()),
        result: "BASE64_IMAGE".to_string(),
        internal_chat_message_metadata_passthrough: None,
    });

    let persisted = crate::policy::persisted_rollout_items(
        std::slice::from_ref(&item),
        codex_protocol::protocol::ThreadHistoryMode::Legacy,
    );

    let RolloutItem::ResponseItem(ResponseItem::ImageGenerationCall {
        result: original_result,
        ..
    }) = &item
    else {
        panic!("expected original image generation item");
    };
    assert_eq!(original_result, "BASE64_IMAGE");
    let [
        RolloutItem::ResponseItem(ResponseItem::ImageGenerationCall {
            result: persisted_result,
            revised_prompt,
            ..
        }),
    ] = persisted.as_slice()
    else {
        panic!("expected persisted image generation item");
    };
    assert!(persisted_result.is_empty());
    assert_eq!(revised_prompt.as_deref(), Some("A blue square"));
}
