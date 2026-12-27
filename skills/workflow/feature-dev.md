# feature-dev

Develop one independently testable feature. Keep the plan in the conversation unless the user requests a file.

## 1. Clarify requirements

State the current behavior, desired outcome, constraints and exclusions. Define observable acceptance criteria. Ask only about gaps that affect a decision.

## 2. Propose a design

Propose the smallest viable change and explain its main trade-off. Trace affected interfaces and callers. State what must keep working and where the impact stops.

Include a **minimum test checklist** in the first proposal. Fill in one item per distinct check.

- [ ] Functional — acceptance criterion → input and command or steps → expected result or tolerance.
- [ ] Regression — existing behavior at risk → affected caller and command or steps → unchanged result.

Cover each criterion and credible risk, including relevant boundary and failure cases. Prefer the cheapest reliable check. Drop checks that add no coverage. If no regression check applies, explain why.

Consult the [example index](../../docs/testing.md) only when choosing examples. Run the full suite only when shared impact cannot be bounded or the user requests it.

## 3. Review the proposal

Check for a simpler alternative, missed callers and gaps in coverage. Present the design, impact and checklist together. Flag assumptions and decisions for the user.

## 4. Iterate and confirm

Revise the affected requirements, design and tests. Summarize changes and repeat review until the user has confirmed or delegated the scope, design and checks. Reuse prior confirmations.

## 5. Implement

Capture needed baselines before editing. Implement the agreed behavior and tests. If scope, contracts or risks change, return to step 2 and review the affected decisions.

## 6. Test the feature

Run the functional checks against the acceptance criteria. Fix failures and rerun affected checks.

## 7. Test for regressions

Compare at-risk behaviors with their baselines under matching conditions. Investigate differences and rerun checks invalidated by fixes.

Report evidence per item. Mark only passing checks `[x]`. Explain failures and skips. Mark the corresponding TODO complete only when all required checks pass.
