use crate::catalog::SkillSourceKind;

pub(crate) const HOST_READ_INSTRUCTIONS: &str = "For `name` or `plugin:name`, read `SKILL.md` with `skills.read` using the listed name as `package`.";

pub(crate) const COMPACT_HOST_PATHS: &str =
    codex_prompt_texts::text!("ext/skills/catalog_prompt/compact_host_paths.md");

const RESOURCE_ALIAS_INSTRUCTIONS: &str =
    codex_prompt_texts::text!("ext/skills/catalog_prompt/resource_alias_instructions.md");

/// Grouped listings explain discovery beside the rows, before these shared reading rules.
pub(crate) fn grouped_usage_instructions() -> String {
    source_usage_instructions("description", "")
}

fn source_usage_instructions(trigger: &str, direct_read: &str) -> String {
    format!(
        codex_prompt_texts::text!(
            "ext/skills/catalog_prompt/skills_how_to_use_with_source_locators.md"
        ),
        trigger = trigger,
        direct_read = direct_read
    )
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SkillPromptKind {
    Unaliased,
    HostAliases,
    CompactHostAliases,
    ResourceAliases,
    ResourceAliasesV2,
}

impl SkillPromptKind {
    pub(crate) fn for_aliased_source(source: &SkillSourceKind) -> Self {
        match source {
            SkillSourceKind::Host => Self::HostAliases,
            SkillSourceKind::Executor | SkillSourceKind::Cloud => Self::ResourceAliases,
            SkillSourceKind::Custom(_) => Self::Unaliased,
        }
    }

    pub(crate) fn alias_instructions(self) -> Option<&'static str> {
        match self {
            Self::ResourceAliases | Self::ResourceAliasesV2 => Some(RESOURCE_ALIAS_INSTRUCTIONS),
            Self::Unaliased | Self::HostAliases | Self::CompactHostAliases => None,
        }
    }
}

/// Prompt layout and description policy shared by rendering and budget accounting.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct SkillPrompt {
    pub(crate) kind: SkillPromptKind,
    pub(crate) omit_descriptions: bool,
    pub(crate) pathless_host_skills: bool,
}

impl SkillPrompt {
    pub(crate) fn uses_compact_paths(self) -> bool {
        self.kind == SkillPromptKind::CompactHostAliases && !self.pathless_host_skills
    }

    fn intro(self) -> String {
        let (names, with_locator) = if self.omit_descriptions {
            ("name", "name and")
        } else {
            ("name and description", "name, description, and")
        };
        match self.kind {
            SkillPromptKind::CompactHostAliases => if self.pathless_host_skills {
                HOST_READ_INSTRUCTIONS
            } else {
                COMPACT_HOST_PATHS
            }
            .to_owned(),
            SkillPromptKind::HostAliases => {
                let fields = if self.pathless_host_skills {
                    format!("{names}. Pass the listed name as `package` to `skills.read`")
                } else {
                    format!(
                        "{with_locator} a short path that can be expanded into an absolute path using the skill roots table"
                    )
                };
                format!(
                    codex_prompt_texts::text!(
                        "ext/skills/catalog_prompt/skills_intro_with_host_aliases.md"
                    ),
                    fields = fields
                )
            }
            SkillPromptKind::Unaliased => {
                let (fields, host) = if self.pathless_host_skills {
                    (
                        names.to_owned(),
                        "Host skill names are passed as `package` to `skills.read`",
                    )
                } else {
                    (
                        format!("{with_locator} source locator"),
                        "`file` locators are on the host filesystem",
                    )
                };
                format!(
                    codex_prompt_texts::text!(
                        "ext/skills/catalog_prompt/skills_intro_with_source_locators.md"
                    ),
                    fields = fields,
                    host = host
                )
            }
            SkillPromptKind::ResourceAliases | SkillPromptKind::ResourceAliasesV2 => format!(
                codex_prompt_texts::text!(
                    "ext/skills/catalog_prompt/skills_intro_with_resource_aliases.md"
                ),
                with_locator = with_locator
            ),
        }
    }

    pub(crate) fn usage_instructions(self) -> String {
        let (fields, trigger) = if self.omit_descriptions {
            ("name", "name")
        } else {
            ("name + description", "description")
        };
        let paths_only = |text| if self.pathless_host_skills { "" } else { text };
        match self.kind {
            SkillPromptKind::Unaliased
            | SkillPromptKind::ResourceAliases
            | SkillPromptKind::ResourceAliasesV2 => {
                let locator = paths_only(" + source locator");
                let (host, read_host) = if self.pathless_host_skills {
                    (
                        "Host skills",
                        "For a host skill, pass the listed name directly to `skills.read` as `package`.",
                    )
                } else {
                    (
                        "`file` entries",
                        "For a `file` entry, open the listed path.",
                    )
                };
                let direct_read = format!(
                    codex_prompt_texts::text!("ext/skills/catalog_prompt/direct_read.md"),
                    read_host = read_host
                );
                let usage = source_usage_instructions(trigger, &direct_read);
                format!(
                    codex_prompt_texts::text!(
                        "ext/skills/catalog_prompt/skills_how_to_use_with_direct_read.md"
                    ),
                    fields = fields,
                    locator = locator,
                    host = host,
                    usage = usage
                )
            }
            SkillPromptKind::HostAliases | SkillPromptKind::CompactHostAliases => {
                let path = paths_only(" + short path");
                let location = paths_only(
                    " at the listed paths after expanding the matching alias from `### Skill roots`",
                );
                let expanded = paths_only("expanded ");
                let target = if self.pathless_host_skills {
                    "its `SKILL.md`"
                } else {
                    "the path"
                };
                let open = if self.pathless_host_skills {
                    "pass the listed name as `package` to `skills.read`"
                } else {
                    "expand the listed short `path` with the matching alias from `### Skill roots`, then open"
                };
                format!(
                    codex_prompt_texts::text!(
                        "ext/skills/catalog_prompt/skills_how_to_use_with_host_aliases.md"
                    ),
                    fields = fields,
                    path = path,
                    location = location,
                    trigger = trigger,
                    target = target,
                    open = open,
                    expanded = expanded
                )
            }
        }
    }
}

pub(crate) fn render_available_skills_body(
    prompt: SkillPrompt,
    skill_root_lines: &[String],
    skill_lines: &[String],
) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push("## Skills".to_string());
    lines.push(prompt.intro());
    if !skill_root_lines.is_empty() {
        lines.push("### Skill roots".to_string());
        if prompt.kind == SkillPromptKind::ResourceAliasesV2 {
            lines.push(
                codex_prompt_texts::text!("ext/skills/catalog_prompt/skill_roots_mapping_note.md")
                    .to_string(),
            );
        }
        lines.extend(skill_root_lines.iter().cloned());
    }
    if skill_lines
        .iter()
        .any(|line| line.contains("(executor package: ") || line.contains("(cloud package: "))
    {
        lines.push(
            codex_prompt_texts::text!(
                "ext/skills/catalog_prompt/skill_package_read_instructions.md"
            )
            .to_string(),
        );
    }
    lines.push("### Available skills".to_string());
    lines.extend(skill_lines.iter().cloned());

    format!("\n{}\n", lines.join("\n"))
}
