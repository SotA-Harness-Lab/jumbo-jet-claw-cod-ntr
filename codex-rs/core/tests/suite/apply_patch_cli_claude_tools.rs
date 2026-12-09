// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::claude_tools::ev_bash_call;
use pretty_assertions::assert_eq;

/// A patch `Bash` hands to `apply_patch` after a `cd` into a missing directory is refused.

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn intercepted_patch_requires_a_valid_working_directory() -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_wine_exec!(Ok(()), "uses a POSIX shell heredoc and cd command");
    skip_if_no_network!(Ok(()));

    let harness = apply_patch_harness_with(|builder| {
        builder.with_model("gpt-5.5").with_config(claude_tools_on)
    })
    .await?;
    harness.write_file("README.md", "keep me\n").await?;
    harness.create_dir_all("sub").await?;
    let patch = "apply_patch <<'EOF'
*** Begin Patch
*** Delete File: ../README.md
*** End Patch
EOF";
    mount_sse_sequence(
        harness.server(),
        vec![
            sse(vec![
                // `Bash` takes no working directory of its own, so there is no third case.
                ev_bash_call("cd", &format!("cd missing && {patch}")),
                ev_bash_call("parent", &format!("cd missing/../sub && {patch}")),
                ev_completed("calls"),
            ]),
            sse(vec![ev_completed("done")]),
        ],
    )
    .await;

    harness.submit("apply the patch").await?;

    assert_eq!(harness.read_file_text("README.md").await?, "keep me\n");
    for call_id in ["cd", "parent"] {
        let output = harness.function_call_stdout(call_id).await;
        assert!(
            output.contains("Cannot change directory") && output.contains("missing"),
            "{output}"
        );
    }
    Ok(())
}
