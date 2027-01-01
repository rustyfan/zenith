# feature-dev

Develop one independently testable feature. Keep plans in the conversation unless the user requests a file.

Report acceptance and regression evidence in the conversation. Use test outputs as working files. Skip report generation and archival unless the user also requests a stage summary, comparison report or archive. In that case, follow [conclusion](conclusion.md) using the verified results.

**Avoid premature optimization.** Unless performance optimization is an explicit goal, limit performance work to measuring and reporting the feature's impact. Compare the baseline and implementation under matching conditions. Report both values and the delta, including any slowdown. Do not tune the implementation in response to these measurements.

## 1. Clarify requirements

State current and desired behavior, constraints and exclusions. Define observable acceptance criteria, including relevant failures. Clarify only gaps that affect a decision.

## 2. Propose a design

Recommend the smallest change that meets the criteria. Trace affected interfaces and callers to identify regression risks and where the impact stops.

Include a **minimum test checklist** in the first proposal, one item per distinct check.

- [ ] Functional, regression or both → criteria and risks covered → inputs, conditions and command or steps → expected result or tolerance.

Cover all criteria and credible risks, including relevant boundaries. Prefer the cheapest reliable checks. Keep requested checks and drop any others that add no coverage. Justify omitting regression tests.

Consult the [example index](../../docs/testing.md) only when choosing examples. Run the full suite only when shared impact cannot be bounded or the user requests it.

## 3. Assess feasibility and choose a path

### 3.1 Assess impact and difficulty

For each feature, assess both dimensions before running experiments. Scale the depth of the assessment to the change.

- **Impact** — Trace affected callers, shared contracts, state and data. Identify the users or results exposed to a failure and how easily it can be reversed.
- **Difficulty** — Identify unfamiliar algorithms, integration constraints and uncertain assumptions. Check what existing code, tests and measurements already establish and how easily remaining failures can be detected.

### 3.2 Assess risk and confirm the user's choice

Use impact to estimate the consequences of failure and difficulty to estimate its likelihood. Give a brief risk judgment with reasons, the most consequential uncertainty and a recommendation.

- Recommend **direct implementation** when risks are bounded and the planned acceptance tests can catch failures cheaply.
- Recommend a **small sandbox demo** when an unresolved assumption could invalidate the design or cause costly rework. State the specific question, pass condition, isolation boundary, time limit and how the result would change the decision.

Present both paths and let the user choose. If the user has already chosen a path for this proposal, honor it. Otherwise wait for their choice. The risk assessment is required on both paths. Direct implementation proceeds through steps 4 and 5 without a demo.

Run a demo only with explicit approval. Keep it isolated and reversible, and report evidence, conditions and limits.

- **Feasible** — All critical assumptions hold. Proceed to review.
- **Infeasible** — A critical assumption fails. Revise the design (step 2) or clarify conflicting requirements (step 1).
- **Inconclusive** — Name the missing evidence and cheapest next check. Pause only dependent work.

## 4. Review the proposal

Check for simpler options, missed callers and coverage gaps. Present the recommendation, risk assessment and test checklist together. Include demo findings if available. Flag any unverified assumptions that could affect the decision.

## 5. Get user confirmation

After presenting the proposal, obtain explicit approval of the current proposal before implementation. The user can approve the reviewed proposal and choose direct implementation in one reply. The initial feature request, general delegation or a choice about the demo alone does not approve the proposal.

For changes, revisit step 1 for requirements and step 2 for design or coverage gaps. Reassess affected risks and ask before extending a demo to new assumptions. Repeat only affected checks and reviews, summarize the changes and present the revised proposal for explicit user approval.

## 6. Implement

Proceed only if implementation is in scope and the user has approved the proposal. Capture needed baselines before editing. Implement the agreed behavior and tests. If scope, contracts or risks change, pause affected work and return to step 5.

## 7. Test the feature

Run functional checks against the implementation. Feasibility evidence alone cannot establish acceptance.

For improvement goals, compare before and after under matching conditions. Report both results, the change, and whether it meets the acceptance criterion. If the evidence is inconclusive, state what is missing.

## 8. Test for regressions

Reuse results from checks covering both purposes. Compare with baselines under matching conditions. Distinguish pre-existing failures from regressions.

For failures in either stage, return to step 6 for in-scope fixes. Preserve acceptance criteria and rerun only invalidated checks.

Report evidence per item. Mark only passes `[x]`. Explain failures and label skipped or blocked checks unverified.

## 9. Commit the feature locally

Once all required checks pass, create exactly one commit for the feature on the current local development branch before starting the next feature. Review the diff to include only this feature's changes. Preserve unrelated staged and unstaged work.

Verify the commit before marking the feature and its corresponding TODO complete. Report the branch and short commit hash. Push only when the user explicitly requests it for the current task.
