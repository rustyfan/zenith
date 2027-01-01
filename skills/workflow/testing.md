# testing

Run checks and report evidence within scope. Test artifacts are allowed. Do not edit code, tests or configuration, change branches, fix failures or commit. Report any missing instrumentation or API support.

## 1. Plan the checks

Identify the target, acceptance criteria and risks. Keep standalone tests within the user's request. For implementation, cover the agreed behavior and affected callers. For conclusion, supplement only missing or invalidated evidence.

Separate required checks from observations. Performance is observational unless the user sets an explicit target.

Choose the smallest reliable set of functional and regression checks. Include all requested checks and justify omitting regression coverage. Specify inputs, steps, expected results or tolerances, performance metrics and other requested data. Consult the [example index](../../docs/testing.md) when selecting examples. Run the full suite only on request or when the impact cannot be bounded.

## 2. Preserve the baseline

Use a separate output directory per run. For tools with fixed output paths, copy existing results to a unique directory before each run.

For implementation, capture the original state and measurements before the first edit. Record the revision, local changes, run IDs and conditions. Keep the baseline fixed throughout development.

For standalone comparisons, use the requested baseline. If none was specified, reuse compatible existing evidence.

Collect missing baseline measurements only from the original state. If that is impossible, mark the comparison unverified and report what can be checked independently.

## 3. Run the checks

- **Functional** — Verify the expected behavior, boundaries and failure cases against the acceptance criteria.
- **Regression** — Compare affected behavior with the original baseline. Distinguish new regressions from pre-existing failures and flag uncertain causes.

For implementation, follow the agreed plan and collect performance and other requested data for both kinds of checks. Match conditions across runs and reuse results that cover both purposes.

## 4. Report results

Present evidence per check in the final reply. Mark only passes `[x]`, explain failures and label skipped or blocked checks unverified.

Show all data in scope. Use a compact table for comparable metrics with conditions, units, baseline, result, change (including slowdowns) and target status. Explain missing or incomparable data.

Standalone testing ends with the results. When verifying a feature, return the findings to [implementation](implementation.md#5-verify-and-fix). Use [conclusion](conclusion.md) only for requested summaries, reports or archives.
