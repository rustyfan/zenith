# conclusion

Summarize a stage of work or compare results for a decision. This workflow can start from existing evidence at any point in development.

## 1. Clarify the comparison

Before collecting data, summarize the comparison for the user. Use the conversation and available project context to cover three points.

- **Scope** — Identify the baseline, alternatives, revisions or time period, cases to include and explicit exclusions.
- **Context** — Explain what changed, which conditions must match and which constraints or trade-offs matter.
- **Output** — State the questions the report must answer, the criteria for judging each result and any requested format, destination or size limit.

Ask only about gaps that could change the comparison or deliverable. Proceed when the brief is clear. Treat a proposed outcome as a claim to check and leave the verdict open.

## 2. Collect and compare evidence

1. Start with existing runs, test results, revision history and user-provided material. Match each question to its evidence. Identify the source, revision, settings and units for each result.
2. Check that cases, controls and measurement definitions match. Reuse valid results. Follow [testing](testing.md) for supplemental runs, limited to missing or invalidated cases within scope. Use the [CLI guide](../../docs/cli.md) when running research tools.
3. Compare like cases side by side. For measurements, give before and after values, the change in original units and the percentage change when meaningful. Omit percentages for a zero baseline. For qualitative changes, show matched examples and describe the observable difference. Explain which direction is better and include costs, regressions and exceptions.
4. Judge each question against the agreed criteria. Separate observations from interpretation and recorded user decisions. Flag missing evidence, uncertainty and mismatched conditions. If a verdict is unsupported, say what remains unknown and which check would resolve it.

## 3. Present and archive a compact visual report

Lead with the verdict and its scope. Explain in plain language what changed, by how much and why it matters. State where the conclusion stops applying.

- Use a small comparison table by default. Group rows by case and show units, before, after, change and verdict. Use a chart for a trend or matched, labeled views for visual differences. Keep scales, framing, exposure and crop coordinates consistent. Identify previews and the region or full input used for each metric.
- Include the essential evidence in the report so it remains readable without the working directory. Add a short source note with run IDs or revisions, key controls, and where to find or reproduce the source data. Include recorded decisions and open questions when relevant.
- Honor the user's delivery preference, including chat-only summaries. Otherwise save `conclusions/<YYYY-MM-DD>-<topic>/report.md` with only the small local assets needed to see the difference. Use relative links and preserve earlier reports. Prefer a focused crop or compressed preview that retains the feature under review.
- Leave raw captures, full logs, intermediate files and duplicate exports out of the archive by default. Keep explicitly requested originals separate from the compact report. Do not delete source data to reduce report size.
- Check the report against the source values, open it offline and verify that labels, links and visual differences are legible. Share the main finding, report path and total archive size. For a chat-only answer, deliver the comparison inline.
