// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::sync::Arc;

use codex_claude_compat::tools::read::ImageDetail;
use codex_tools::ToolName;
use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;

use super::image_error;
use super::install;
use super::view_image_arguments;
use crate::function_tool::FunctionCallError;
use crate::tools::claude::ToolSwap;
use crate::tools::claude::environment::EnvironmentSelector;
use crate::tools::handlers::ViewImageHandler;
use crate::tools::handlers::view_image_spec::ViewImageToolOptions;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::ToolRegistry;

/// The `detail` parameter of `Read` in a turn whose `view_image` has `options`, or in a turn
/// without `view_image`.
fn detail_parameter(options: Option<ViewImageToolOptions>) -> Value {
    let mut registry = ToolRegistry::from_tools(
        options.map(|options| Arc::new(ViewImageHandler::new(options)) as Arc<dyn CoreToolRuntime>),
    );
    let mut swap = ToolSwap::new(&mut registry);
    install(&mut swap, EnvironmentSelector::default());
    assert!(registry.tool(&ToolName::plain("view_image")).is_none());
    let read = registry
        .tool(&ToolName::plain("Read"))
        .expect("Read is registered");
    let spec = serde_json::to_value(read.spec()).expect("tool spec should serialize");
    spec["parameters"]["properties"]["detail"].clone()
}

fn options(
    can_request_original_image_detail: bool,
    unified_image_budget: bool,
) -> Option<ViewImageToolOptions> {
    Some(ViewImageToolOptions {
        can_request_original_image_detail,
        unified_image_budget,
        environment_id_description: None,
    })
}

#[test]
fn detail_is_offered_where_view_image_offers_it() {
    let detail = detail_parameter(options(
        /*can_request_original_image_detail*/ true, /*unified_image_budget*/ false,
    ));
    assert_eq!(detail["type"], json!("string"));
    assert_eq!(detail["enum"], json!(["high", "original"]));
    assert_eq!(
        detail["description"],
        json!(codex_claude_compat::tools::read::DETAIL_PARAM_DESCRIPTION)
    );

    // A model that takes no original resolution has nothing to ask for.
    assert_eq!(
        detail_parameter(options(
            /*can_request_original_image_detail*/ false, /*unified_image_budget*/ false,
        )),
        Value::Null
    );
    // Under the unified image budget every image is sent at its original resolution.
    assert_eq!(
        detail_parameter(options(
            /*can_request_original_image_detail*/ true, /*unified_image_budget*/ true,
        )),
        Value::Null
    );
    assert_eq!(detail_parameter(None), Value::Null);
}

#[test]
fn detail_is_handed_to_the_image_runtime_when_the_call_gives_it() {
    assert_eq!(
        view_image_arguments("/tmp/a.png", Some(ImageDetail::Original)),
        json!({ "path": "/tmp/a.png", "detail": "original" })
    );
    assert_eq!(
        view_image_arguments("/tmp/a.png", Some(ImageDetail::High)),
        json!({ "path": "/tmp/a.png", "detail": "high" })
    );
    assert_eq!(
        view_image_arguments("/tmp/a.png", None),
        json!({ "path": "/tmp/a.png" })
    );
}

#[test]
fn errors_of_the_image_runtime_name_read() {
    assert_eq!(
        image_error(FunctionCallError::RespondToModel(
            "view_image handler received unsupported payload".to_string()
        )),
        FunctionCallError::RespondToModel("Read handler received unsupported payload".to_string())
    );
    assert_eq!(
        image_error(FunctionCallError::Fatal("view_image".to_string())),
        FunctionCallError::Fatal("view_image".to_string())
    );
}
