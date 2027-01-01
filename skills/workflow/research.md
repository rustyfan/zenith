# Research

Keep research theoretical and grounded in Zenith's code and published evidence. Do not build demos, change engine code or run experiments.

Start at step 1 for open-ended research. For supplied proposals, use step 3 for review or steps 3–4 for comparison. For revisions, repeat only affected steps.

## 1. Clarify requirements

Read the relevant code and distinguish stated goals from inferred intent. Reuse prior answers and clarify in multiple rounds as needed.

- **Direction** — Define the question, current behavior, desired change and success criteria.
- **Boundaries** — Identify required, permitted and excluded module changes, interfaces and behaviors to preserve, hard constraints and failure cases.
- **Priorities** — Suggest relevant criteria such as performance, output quality, maintainability, simplicity and elegance, extensibility, reliability, edge cases and integration feasibility. Ask which are mandatory, primary or secondary.

Summarize your understanding and obtain explicit user confirmation before exploring alternatives.

## 2. Explore alternatives

Search papers, engineering blogs, conference and workshop talks, technical designs and existing implementations. Explore related fields facing similar problems and constraints.

Group minor variants and include simpler alternatives when viable. For each approach, cite sources and summarize the core idea, assumptions and limits of the evidence.

## 3. Assess feasibility

When starting here, reuse known criteria and priorities. Ask only about gaps that could change the assessment.

- **Fit** — Trace Zenith's current behavior through modules, callers, data flow and shared contracts. Identify reuse opportunities, required changes and failure modes. Exclude candidates that violate hard constraints from the ranking.
- **Scores** — Score each candidate against the agreed criteria on a common scale, such as 1 (poor) to 5 (strong). Use sources and code paths to explain how each design property affects Zenith and justifies the score. Separate predictions from measurements and flag uncertainties that could change the ranking.
- **Ranking** — Explain how user preferences determine the order. Use a weighted average for explicit weights. For ordered priorities, compare group averages from highest to lowest priority, using each subsequent group only to break ties.

## 4. Review proposals

For open-ended research, show the top three eligible proposals and explain if fewer qualify. For user-supplied proposals, show all and explain any constraint violations.

Rank eligible proposals by descending score. Show scores by criterion and overall or by priority group. Justify ranks with evidence, trade-offs and uncertainties. Recommend one based on user priorities and invite selection or refinement. If none qualify, explain why and revisit boundaries with the user.

## 5. Confirm the proposal

Address follow-up questions. If revised requirements, assumptions or preferences could change the choice, rescore affected options and present the updated ranking. Obtain explicit user confirmation of the final choice.

Save the confirmed proposal as `docs/proposals/<proposal name>.md`, creating the directory if needed. Link it in the conversation. Briefly cover the problem, boundaries, success criteria, sources, core idea, properties, trade-offs and high-level flow. Omit code, formulas and implementation details.

Proceed to [implementation](implementation.md) only if the user also requested it.
