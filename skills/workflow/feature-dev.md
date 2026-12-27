# feature-dev

Develop one independently testable feature. Keep plans in the conversation unless the user requests a file.

## 1. Clarify requirements

State current and desired behavior, constraints and exclusions. Define observable acceptance criteria, including relevant failures. Clarify only gaps that affect a decision.

## 2. Propose a design

Recommend the smallest change that meets the criteria. Trace affected interfaces and callers to identify regression risks and where the impact stops.

Include a **minimum test checklist** in the first proposal, one item per distinct check.

- [ ] Functional, regression or both → criteria and risks covered → inputs, conditions and command or steps → expected result or tolerance.

Cover all criteria and credible risks, including relevant boundaries. Prefer the cheapest reliable checks. Keep requested checks and drop any others that add no coverage. Justify omitting regression tests.

Consult the [example index](../../docs/testing.md) only when choosing examples. Run the full suite only when shared impact cannot be bounded or the user requests it.

## 3. Check feasibility

Define a pass condition for each assumption that could invalidate the design. Start with existing code, documentation or comparable measurements. If needed, run a small, isolated, reversible experiment with a time limit. Record evidence, conditions and limits.

- **Feasible** — All critical assumptions hold. Proceed to review.
- **Infeasible** — A critical assumption fails. Revise the design (step 2) or clarify conflicting requirements (step 1).
- **Inconclusive** — Name the missing evidence and cheapest next check. Pause only dependent work.

## 4. Review the proposal

Check for simpler options, missed callers and coverage gaps. Present the recommendation, impact, feasibility findings and checklist together.

## 5. Iterate and confirm

Revisit step 1 for changed requirements, step 2 for design or coverage gaps and step 3 for new assumptions. Repeat only affected checks and reviews. Summarize changes.

Honor prior approvals and delegation. Pause for requested review or decisions beyond delegated authority. Proceed only if implementation is in scope.

## 6. Implement

Capture needed baselines before editing. Implement the agreed behavior and tests. Revisit step 5 if scope, contracts or risks change.

## 7. Test the feature

Run functional checks against the implementation. Feasibility evidence alone cannot establish acceptance.

## 8. Test for regressions

Reuse results from checks covering both purposes. Compare with baselines under matching conditions. Distinguish pre-existing failures from regressions.

For failures in either stage, return to step 6 for in-scope fixes. Preserve acceptance criteria and rerun only invalidated checks.

Report evidence per item. Mark only passes `[x]`. Explain failures and label skipped or blocked checks unverified. Complete the corresponding TODO only when all required checks pass.
