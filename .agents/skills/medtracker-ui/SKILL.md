---
name: medtracker-ui
description: Design, implement, audit or review MedTracker web UI changes. Use for Tera templates, shared components, styling, themes, browser interactions and remediation of existing UI inconsistencies.
---

# MedTracker UI

Read [the UI guide](../../../docs/ui.md) before choosing components. Follow
[the repository verification rules](../../../AGENTS.md#web-ui-design-and-review).

## Establish what exists

- Run `task ui:lint` and keep the initial report outside the checkout for
  comparison. Check each candidate against the source, recorded decisions
  and the rendered page. Several tools can flag the same class.
- Inspect the signed-in journey on desktop and mobile. Use synthetic data.
  For an audit, distinguish current rendered evidence from older captures
  and source-only findings. State which states remain unseen.
- Trace the control from its Tera call site through shared components and
  styles to its destination or effect. Check for another route to the same
  action, including fixed trays. Explain the unmet need before adding a control.
- Check the locked DaisyUI version and the corresponding upstream component
  examples. Inspect the installed rules when the rendered result differs.

## Decide what to change

- Compare the result with the guide. Look for a recorded decision in an ADR,
  docs or code before treating a difference as a defect. Cite the decision
  and check its scope. A repeated pattern or a test that pins a class is
  insufficient evidence of intent.
- For remediation, identify the user impact and the rule involved. Find
  the smallest change at the source of the problem. Check all callers before
  changing a shared rule. Separate unrelated findings into later stages.
- Apply agreed choices directly. Ask before establishing an undecided reusable
  convention. For a departure, follow the guide's upstream investigation and
  exception process. Stop before implementing an unapproved override.

## Verify or review

Run `task ui:lint` again. Report the warnings resolved, any new findings
and any false positives in the changed area. Keep the rules intact when
fixing a screen.

Check the rendered result, keyboard access, accessible names, destinations
and relevant states as required by AGENTS.md. If a test couples behaviour
to presentation, preserve its behavioural guarantee while removing the
incidental styling dependency.

In review, flag clear new violations as blocking. Report the location,
affected task, recorded rule and proposed correction. Identify uncertainty
and missing evidence explicitly. Keep review-only work read-only.
