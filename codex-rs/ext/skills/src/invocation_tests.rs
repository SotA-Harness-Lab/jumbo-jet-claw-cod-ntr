// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: test through Claude Code's tool set

use pretty_assertions::assert_eq;

use super::*;
use crate::catalog::SkillAuthority;
use crate::catalog::SkillCatalog;
use crate::catalog::SkillCatalogEntry;
use crate::catalog::SkillPackageId;
use crate::catalog::SkillResourceId;

fn detect_executor_skill(command: &str, environments: &[&str]) -> Option<SkillInvocation> {
    let (turn_store, step_store) = executor_skill_stores(environments);
    detect_implicit_skill_invocation(
        &turn_store,
        &step_store,
        "executor-a",
        command,
        &PathUri::parse("file:///skills").expect("valid workdir URI"),
        /*native_workdir*/ None,
    )
}

fn detect_executor_skill_read(path: &str, environments: &[&str]) -> Option<SkillInvocation> {
    let (turn_store, step_store) = executor_skill_stores(environments);
    detect_implicit_skill_read(
        &turn_store,
        &step_store,
        "executor-a",
        &PathUri::parse(path).expect("valid file URI"),
        /*native_path*/ None,
    )
}

/// The turn and step stores of a turn whose `environments` each have the skill `demo`.
fn executor_skill_stores(environments: &[&str]) -> (ExtensionData, ExtensionData) {
    let skill_path = PathUri::parse("file:///skills/demo/SKILL.md").expect("valid skill URI");
    let catalog = SkillCatalog {
        is_partial: false,
        entries: environments
            .iter()
            .map(|environment| {
                SkillCatalogEntry::new(
                    SkillPackageId(format!("skill://{environment}/demo")),
                    SkillAuthority::new(SkillSourceKind::Executor, *environment),
                    format!("{environment}-skill"),
                    "test skill",
                    SkillResourceId::environment(
                        format!("skill://{environment}/demo/SKILL.md"),
                        *environment,
                        skill_path.clone(),
                    ),
                )
            })
            .collect(),
        warnings: Vec::new(),
    };
    let turn_store = ExtensionData::new("test-turn");
    let step_catalog = crate::step_state::SkillStepCatalog::new(
        /*cloud*/ None,
        catalog,
        /*discovery_v2*/ false,
        Default::default(),
    );
    let step_store = ExtensionData::new("step");
    step_store.insert(crate::step_state::SkillsStepState {
        catalog_layout: Default::default(),
        discovery_v2: false,
        tools_enabled: true,
        catalog: step_catalog,
        host_catalog: None,
        host_reads: None,
        cloud_status: crate::step_state::CatalogStatus::Unavailable,
        config: crate::SkillsExtensionConfig {
            include_instructions: true,
            catalog_layout: Default::default(),
            catalog_deltas_enabled: false,
            omit_descriptions: false,
            max_context_tokens: None,
            bundled_skills_enabled: false,
            cloud_skill_enabled: false,
        },
    });
    (turn_store, step_store)
}

#[test]
fn detects_executor_skill_document_reads() {
    let invocation = detect_executor_skill("cat demo/SKILL.md", &["executor-a"])
        .expect("document read should identify the executor skill");

    assert_eq!(invocation.skill_name, "executor-a-skill");
    assert!(matches!(
        invocation.location,
        SkillInvocationLocation::Resource { id, .. }
            if id == "skill://executor-a/demo/SKILL.md"
    ));
}

#[test]
fn detects_executor_skill_script_runs() {
    let invocation = detect_executor_skill("python demo/scripts/run.py", &["executor-a"])
        .expect("script execution should identify the executor skill");

    assert_eq!(invocation.skill_name, "executor-a-skill");
}

#[test]
fn ignores_matching_paths_from_other_environments() {
    let invocation = detect_executor_skill("cat demo/SKILL.md", &["executor-b", "executor-a"])
        .expect("matching path should resolve to the execution environment");

    assert_eq!(invocation.skill_name, "executor-a-skill");
    assert!(detect_executor_skill("cat demo/SKILL.md", &["executor-b"]).is_none());
}

#[test]
fn ignores_commands_without_skill_access() {
    assert!(detect_executor_skill("echo hello", &["executor-a"]).is_none());
}

#[test]
fn a_file_tool_reading_an_executor_skill_document_invokes_the_skill() {
    let invocation = detect_executor_skill_read("file:///skills/demo/SKILL.md", &["executor-a"])
        .expect("reading the document should identify the executor skill");

    assert_eq!(invocation.skill_name, "executor-a-skill");
    assert!(matches!(
        invocation.location,
        SkillInvocationLocation::Resource { id, .. }
            if id == "skill://executor-a/demo/SKILL.md"
    ));
    assert!(
        detect_executor_skill_read("file:///skills/demo/scripts/run.py", &["executor-a"]).is_none()
    );
    assert!(detect_executor_skill_read("file:///skills/demo/SKILL.md", &["executor-b"]).is_none());
}
