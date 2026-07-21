use super::*;
use codex_app_server_protocol::ImageGenerationItem;
use codex_app_server_protocol::McpToolCallResult;
use codex_app_server_protocol::McpToolCallStatus;
use codex_app_server_protocol::TurnItemsView;
use codex_app_server_protocol::TurnStatus;
use codex_utils_absolute_path::test_support::PathBufExt;
use codex_utils_absolute_path::test_support::test_path_buf;
use pretty_assertions::assert_eq;

#[test]
fn sanitizes_inline_media_without_removing_historical_tool_text() {
    let mut turns = vec![Turn {
        id: "turn-1".to_string(),
        items: vec![
            ThreadItem::McpToolCall {
                id: "mcp-1".to_string(),
                server: "computer".to_string(),
                tool: "click".to_string(),
                status: McpToolCallStatus::Completed,
                arguments: serde_json::json!({"x": 1, "y": 2}),
                app_context: None,
                mcp_app_resource_uri: None,
                plugin_id: None,
                result: Some(Box::new(McpToolCallResult {
                    content: vec![
                        serde_json::json!({"type": "text", "text": "state kept"}),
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
                    })),
                    meta: None,
                })),
                error: None,
                duration_ms: Some(1),
            },
            ThreadItem::DynamicToolCall {
                id: "dynamic-1".to_string(),
                namespace: None,
                tool: "listen".to_string(),
                arguments: serde_json::json!({}),
                status: codex_app_server_protocol::DynamicToolCallStatus::Completed,
                content_items: Some(vec![
                    DynamicToolCallOutputContentItem::InputText {
                        text: "kept".to_string(),
                    },
                    DynamicToolCallOutputContentItem::InputAudio {
                        audio_url: "data:audio/wav;base64,CCCC".to_string(),
                    },
                    DynamicToolCallOutputContentItem::InputImage {
                        image_url: "https://example.com/remote.png".to_string(),
                    },
                ]),
                success: Some(true),
                duration_ms: Some(1),
            },
            ThreadItem::ImageGeneration(ImageGenerationItem {
                id: "image-1".to_string(),
                status: "completed".to_string(),
                revised_prompt: Some("A blue square".to_string()),
                result: "BASE64_IMAGE".to_string(),
                saved_path: Some(test_path_buf("/tmp/image-1.png").abs()),
            }),
        ],
        items_view: TurnItemsView::Full,
        status: TurnStatus::Completed,
        error: None,
        started_at: None,
        completed_at: None,
        duration_ms: None,
    }];

    sanitize_history_turns(&mut turns);

    let ThreadItem::McpToolCall { result, .. } = &turns[0].items[0] else {
        panic!("expected MCP tool call");
    };
    assert_eq!(
        result.as_ref().expect("expected result").content,
        vec![
            serde_json::json!({"type": "text", "text": "state kept"}),
            serde_json::json!({"type": "text", "text": OMITTED_IMAGE}),
            serde_json::json!({"type": "text", "text": OMITTED_RESOURCE}),
        ]
    );
    assert_eq!(
        result.as_ref().expect("expected result").structured_content,
        Some(serde_json::json!({
            "preview": {"type": "text", "text": OMITTED_IMAGE},
        }))
    );

    let ThreadItem::DynamicToolCall { content_items, .. } = &turns[0].items[1] else {
        panic!("expected dynamic tool call");
    };
    assert_eq!(
        content_items.as_ref().expect("expected content"),
        &vec![
            DynamicToolCallOutputContentItem::InputText {
                text: "kept".to_string(),
            },
            DynamicToolCallOutputContentItem::InputText {
                text: OMITTED_AUDIO.to_string(),
            },
            DynamicToolCallOutputContentItem::InputImage {
                image_url: "https://example.com/remote.png".to_string(),
            },
        ]
    );

    let ThreadItem::ImageGeneration(image) = &turns[0].items[2] else {
        panic!("expected image generation item");
    };
    assert!(image.result.is_empty());
    assert_eq!(image.revised_prompt.as_deref(), Some("A blue square"));
    assert_eq!(
        image
            .saved_path
            .as_ref()
            .map(codex_utils_absolute_path::AbsolutePathBuf::as_path),
        Some(std::path::Path::new("/tmp/image-1.png"))
    );
}
