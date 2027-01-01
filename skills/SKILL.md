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

## Task-specific guidance

Read other guidance only as needed. Consult `references/` for required domain knowledge and `workflow/` for procedures that match the task.

For single-feature design, feasibility checks, proposal review, implementation, or testing, follow [feature-dev](workflow/feature-dev.md) through the requested stage.

For a requested stage summary, comparison report or archive of findings, follow [conclusion](workflow/conclusion.md) directly. Routine feature verification stays in feature-dev. When both are requested, reuse the verification results in conclusion.

When running research tools or experiments, consult the [CLI guide](../docs/cli.md) for command usage and the [example index](../docs/testing.md#when-to-run-another-example) to select the appropriate tool.

For [path tracing](../docs/cli.md#path-tracing), use `path_tracing capture` for BMP and HDR PFM images, `path_tracing measure` for trial RMSE and variance, `path_tracing compare` for RMSE between saved PFMs and `path_tracing validate` for reference checks.

For every shading model change, follow the [standard material comparison](references/path-tracing-materials.md). Run the complete `materials` sweep before and after the change under matching conditions.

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
