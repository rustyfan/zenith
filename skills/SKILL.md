---
name: zenith-project
description: Use for feature planning, feasibility checks, architecture and algorithm design, or Rust and Vulkan development, review, and debugging in Zenith.
---

# Zenith project conventions

## Required reading

Read all three files in full before starting any task covered by this skill.

1. [Principles](1.principle.md) for trade-offs between solutions.
2. [Design](2.design.md) for architecture and algorithm design.
3. [Coding](3.coding.md) for implementation conventions.

## Task-specific guidance

Skip both directories by default. Search `references/` only for domain knowledge the task requires and `workflow/` only for a procedure the task requires. Read and follow only matching files.

For single-feature design, feasibility checks, proposal review, implementation, or testing, follow [feature-dev](workflow/feature-dev.md) through the requested stage.

When running research tools or experiments, consult the [CLI guide](../docs/cli.md) for command usage and the [example index](../docs/testing.md#when-to-run-another-example) to select the appropriate tool.

For [path tracing](../docs/cli.md#path-tracing), use `path_tracing capture` for BMP and HDR PFM images, `path_tracing measure` for trial RMSE and variance, `path_tracing compare` for RMSE between saved PFMs and `path_tracing validate` for reference checks. Follow the [engine measurement principles](1.principle.md#engine-measurements).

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
