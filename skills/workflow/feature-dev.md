# feature-dev

Develop one independently testable feature. Keep plans in the conversation unless the user requests a file.

**Avoid premature optimization.** Unless performance optimization is an explicit goal, limit performance work to measuring and reporting the feature's impact. Compare the baseline and implementation under matching conditions. Report both values and the delta, including any slowdown. Do not tune the implementation in response to these measurements.

## 1. Clarify requirements

State current and desired behavior, constraints and exclusions. Define observable acceptance criteria, including relevant failures. Clarify only gaps that affect a decision.

## 2. Propose a design

Recommend the smallest change that meets the criteria. Trace affected interfaces and callers to identify regression risks and where the impact stops.

Include a **minimum test checklist** in the first proposal, one item per distinct check.

- [ ] Functional, regression or both → criteria and risks covered → inputs, conditions and command or steps → expected result or tolerance.

Cover all criteria and credible risks, including relevant boundaries. Prefer the cheapest reliable checks. Keep requested checks and drop any others that add no coverage. Justify omitting regression tests.

Consult the [example index](../../docs/testing.md) only when choosing examples. Run the full suite only when shared impact cannot be bounded or the user requests it.

## 3. Check feasibility (optional)

Let the user decide whether to run this step. If they have not already chosen, briefly explain what the analysis would check, ask whether to run or skip it, and wait for their answer. Run feasibility checks only with explicit user approval. If skipped, go directly to step 4.

Define a pass condition for each assumption that could invalidate the design. Start with existing code, documentation or comparable measurements. If needed, run a small, isolated, reversible experiment with a time limit. Record evidence, conditions and limits.

- **Feasible** — All critical assumptions hold. Proceed to review.
- **Infeasible** — A critical assumption fails. Revise the design (step 2) or clarify conflicting requirements (step 1).
- **Inconclusive** — Name the missing evidence and cheapest next check. Pause only dependent work.

## 4. Review the proposal

Check for simpler options, missed callers and coverage gaps. Present the recommendation, impact and test checklist together. Include feasibility findings if the analysis ran. If it was skipped, flag any unverified assumptions that could affect the decision.

## 5. Get user confirmation

After presenting the proposal, ask the user to approve it or request changes. Stop and wait for explicit approval of the current proposal before implementation. The initial feature request, general delegation and the decision to run or skip feasibility analysis do not count as proposal approval.

For changes, revisit step 1 for requirements and step 2 for design or coverage gaps. Ask before extending feasibility analysis to new assumptions. Repeat only affected checks and reviews, summarize the changes and present the revised proposal for explicit user approval.

## 6. Implement

Proceed only if implementation is in scope and the user has approved the proposal. Capture needed baselines before editing. Implement the agreed behavior and tests. If scope, contracts or risks change, pause affected work and return to step 5.

## 7. Test the feature

Run functional checks against the implementation. Feasibility evidence alone cannot establish acceptance.

For improvement goals, compare before and after under matching conditions. Report both results, the change, and whether it meets the acceptance criterion. If the evidence is inconclusive, state what is missing.

## 8. Test for regressions

Reuse results from checks covering both purposes. Compare with baselines under matching conditions. Distinguish pre-existing failures from regressions.

For failures in either stage, return to step 6 for in-scope fixes. Preserve acceptance criteria and rerun only invalidated checks.

Report evidence per item. Mark only passes `[x]`. Explain failures and label skipped or blocked checks unverified. Complete the corresponding TODO only when all required checks pass.
