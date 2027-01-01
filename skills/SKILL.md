---
name: zenith-project
description: Use for feature planning, feasibility checks, architecture and algorithm design, Rust and Vulkan development, review, debugging, stage summaries and comparison reports in Zenith.
---

# Zenith project conventions

## Required reading

Read all four files in full before starting any task covered by this skill.

1. [Project description](0.project-description.md) for Zenith's purpose.
2. [Principles](1.principle.md) for research, explanations, and trade-offs.
3. [Design](2.design.md) for engine architecture.
4. [Coding](3.coding.md) for implementation conventions.

## Documentation language

Write all project documentation in English, including skills, workflow instructions, references, proposals, plans, reports and generated documentation. Apply this rule to new documents and revisions, including headings, tables, captions and diagram labels. Use the user's preferred language in conversation.

## Task-specific guidance

Consult `workflow/` for procedures that match the task. Use `references/` only to look up Zenith's standard environments, built-in content and tools, including how to access them. Reference documents define no development or workflow requirements.

For feature design, exploration of alternatives, theoretical feasibility analysis or proposal review, follow [Research](workflow/research.md) through the requested stage. Full Research ends with a verified, self-contained Markdown proposal recording the decision, derivations, primary evidence and limits of the conclusion.

For feature implementation or fixes, follow [implementation](workflow/implementation.md) through the requested stage. Start from a proposal or the user's description. Confirm the detailed plan and branch with the user before coding.

For standalone tests or performance measurements, follow [testing](workflow/testing.md) directly. Run the requested checks and report findings without code changes or commits. Implementation uses the same workflow for verification.

For a requested stage summary, comparison report or archive of findings, follow [conclusion](workflow/conclusion.md). Reuse existing test results when available.

When running research tools or experiments, consult the [CLI guide](../docs/cli.md) for command usage and the [example index](../docs/testing.md#when-to-run-another-example) to select the appropriate tool.

For [path tracing](../docs/cli.md#path-tracing), use `path_tracing capture` for BMP and HDR PFM images, `path_tracing measure` for trial RMSE and variance, `path_tracing compare` for RMSE between saved PFMs and `path_tracing validate` for reference checks.

The [material test scene](references/materials-testing.md) reference describes the built-in Lit grid, viewer and CLI access, and available metrics.

When editing these instructions, link another skill only if a specific task depends on it. State when the link applies.

## Scope and communication

### Task boundaries

- For questions, reviews, or diagnoses, leave files unchanged unless the user requests edits.
- Limit edits to the requested outcome and its verification. Skip unrelated refactoring and formatting.
- Keep commits local unless the user explicitly requests a remote push for the current task.

### Responses

- Lead with the answer or result. Omit repeated context and routine steps.
- Use precise technical terms and exact identifiers when referring to code.
- Distinguish verified findings from hypotheses. Flag assumptions or missing checks that could change the conclusion.
