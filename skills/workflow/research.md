# Research

Keep research theoretical and grounded in Zenith's code and published evidence. Do not build demos, change engine code or run experiments.

Start at step 1 for open-ended research. For supplied proposals, use step 3 for review or steps 3–4 for comparison. For full Research, carry the findings through step 6. For revisions, repeat only affected steps and retain confirmed choices that still apply.

## 1. Clarify requirements

Read the relevant code and distinguish stated goals from inferred intent. Reuse prior answers and clarify in multiple rounds as needed.

- **Direction** — Define the question, current behavior, desired change and success criteria.
- **Boundaries** — Identify required, permitted and excluded module changes, interfaces and behaviors to preserve, hard constraints and failure cases.
- **Priorities** — Suggest relevant criteria such as performance, output quality, maintainability, simplicity and elegance, extensibility, reliability, edge cases and integration feasibility. Ask which are mandatory, primary or secondary.

Summarize your understanding and obtain explicit user confirmation before exploring alternatives.

## 2. Explore alternatives

Search papers, engineering blogs, conference and workshop talks, technical designs and existing implementations. Explore related fields facing similar problems and constraints.

Group minor variants and include simpler alternatives when viable. For each approach, cite sources and summarize the core idea, assumptions and limits of the evidence.

Trace material claims to primary evidence as you go. Read the original result, data or implementation in context. Record the exact location, relevant inputs, conditions, units and limitations, including evidence against the proposed explanation. Label secondhand accounts and identify any primary source you could not verify.

## 3. Assess feasibility

When starting here, reuse known criteria and priorities. Ask only about gaps that could change the assessment.

- **Fit** — Trace Zenith's current behavior through modules, callers, data flow and shared contracts. Identify reuse opportunities, required changes and failure modes. Exclude candidates that violate hard constraints from the ranking.
- **Reasoning** — Derive why each proposed change should affect the agreed objective. State the assumptions and intermediate steps. Distinguish what follows from a proof, what a source observed and what remains a prediction for Zenith. Test the argument logically against a boundary case or counterexample where relevant.
- **Applicability** — For each material conclusion, compare the assumptions and scope of the proof with the actual target environment. Check the implementation, numerical precision, workload, hardware and measurement conditions where relevant. Explain how each mismatch or unknown could change the result. Turn every gap into a concrete item for empirical validation, even when the proof is correct.
- **Scores** — Score each candidate against the agreed criteria on a common scale, such as 1 (poor) to 5 (strong). Use sources and code paths to explain how each design property affects Zenith and justifies the score. Separate predictions from measurements and flag uncertainties that could change the ranking.
- **Ranking** — Explain how user preferences determine the order. Use a weighted average for explicit weights. For ordered priorities, compare group averages from highest to lowest priority, using each subsequent group only to break ties.

## 4. Review proposals

For open-ended research, show the top three eligible proposals and explain if fewer qualify. For user-supplied proposals, show all and explain any constraint violations.

Rank eligible proposals by descending score. Show scores by criterion and overall or by priority group. Justify ranks with evidence, trade-offs and uncertainties. Recommend one based on user priorities and invite selection or refinement. If none qualify, explain why and revisit boundaries with the user.

Present the decisive reasoning, its assumptions and the strongest unresolved objection before asking for a choice. Highlight gaps between the proof and the target environment that could change the ranking, along with the checks that would resolve them.

## 5. Confirm the proposal

Address follow-up questions. If revised requirements, assumptions or preferences could change the choice, rescore affected options and present the updated ranking. Obtain explicit user confirmation of the final choice.

## 6. Document and verify the research conclusion

Write the confirmed proposal in English at `docs/proposals/<proposal name>.md`, creating the directory if needed. A reader must be able to reconstruct the decision and check the reasoning without the chat. Keep the opening verdict short and retain the full analysis in the document.

1. **Decision and scope.** State the question, baseline revision, confirmed requirements, priorities, boundaries, success criteria and selected design. Describe how the relevant data flows through Zenith and what changes or stays invariant.
2. **Proof and derivation.** Explain the mechanism in plain language. Define terms, symbols, units and assumptions before using them. Show the logical steps, formulas, intermediate values and worked examples needed to reproduce each important conclusion. For nonmathematical claims, trace the causal argument through the relevant contracts. Give counterexamples or failure cases and state exactly where the proof stops.
3. **Comparison and choice.** Preserve the considered alternatives, exclusions, evidence, scores, aggregation rule and trade-offs. Explain the recommendation, the user's confirmed choice and any change in judgment. Distinguish an engineering preference from a proven result.
4. **Primary evidence.** Cite sources beside the claims they support and include a complete source record. For publications give authors, title, date, stable link or DOI and relevant sections, pages or figures. For project evidence give revisions, paths and symbols. For existing measurements include run identifiers, settings, units, inputs and artifact locations. Include the essential source facts and values in the document so readers can follow the derivation. Identify gaps and distinguish source results from Zenith-specific deductions.
5. **Gaps between proof and practice.** Include a table or numbered list mapping each gap to an empirical check. For each item, identify the claim and its assumptions, the actual conditions or unknowns, the possible effect on the conclusion, and the validation required. Specify the target environment, comparison or control, observable metric, decision criterion and impact on the recommendation. Cite existing evidence for resolved items. Mark untested items as pending and keep the corresponding claims conditional. If no gap is apparent, explain how the relevant assumptions were verified. Keep implementation plans and new experiments outside Research.

Before delivery, check the derivations, numerical examples, score ordering, citations and links against the originals. Verify that the document matches the confirmed decision, preserves all material qualifications and gives every gap a corresponding validation item. Report the conclusion, the most consequential pending checks and the proposal link in the conversation.

Proceed to [implementation](implementation.md) only if the user also requested it.
