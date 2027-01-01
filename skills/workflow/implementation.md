# implementation

Implement one independently testable feature at a time. Keep plans in the conversation unless the user requests a file.

## 1. Clarify the request

Confirm what to build and what stays unchanged. Start from the user's chosen proposal in `docs/proposals/` or their description in the conversation.

## 2. Refine the implementation plan

Trace affected callers and specify changes to files, types, functions and data flow. Resolve each edge case and integration issue with the user. Agree on observable acceptance criteria.

Prepare the [test plan](testing.md#1-plan-the-checks) for the agreed behavior and affected callers.

## 3. Confirm the plan and branch

Present the detailed plan and checks. Obtain explicit approval to implement and confirm whether to use the current branch or create a new one.

## 4. Implement

Use the chosen branch, creating it if requested. [Preserve the baseline](testing.md#2-preserve-the-baseline) for functional and regression checks before the first edit.

Implement the agreed behavior and tests. Optimize only when explicitly requested. If scope, contracts or risks change, pause affected work and revisit steps 2–3.

## 5. Verify and fix

Run the [planned checks](testing.md#3-run-the-checks). Within scope, continue until acceptance criteria are met and regressions caused by this change are fixed. Report slowdowns, fixing them only if they violate an explicit performance target. Report other failures separately.

After each fix, rerun only affected checks against the original baseline and acceptance criteria. Never replace the baseline with a partially implemented or failed version.

## 6. Commit locally and report results

Failed or unverified required checks block the commit. Observations require reporting only.

Once all required checks pass, review the diff and automatically create one commit on the chosen branch. Preserve unrelated staged and unstaged work. Write a concise subject and explain the change, rationale and verification in the body.

Verify the commit and report the branch and short hash. Push only on explicit request for this task.

Include the [test results](testing.md#4-report-results) in the final reply even if the commit is blocked.
