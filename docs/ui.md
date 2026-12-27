# MedTracker web UI

Use this guide for component decisions and the [glossary](glossary.md) for
domain terms. [ADR 0033](adrs/0033-daisyui-component-decisions.md) explains
why DaisyUI is the default.

## Before changing or reviewing the UI

Agents must use the repository's `medtracker-ui` skill for browser templates,
components, styles and interactions, including reviews. Read this guide and
check the upstream examples against the installed DaisyUI version.

When a reusable choice is missing, stop and ask the maintainer. Show the
native options, recommend one and explain the trade-off. Record the answer
here before applying it. Reuse recorded choices within their scope without
asking again.

## Start with DaisyUI

Use the native component and documented variants for the installed DaisyUI
version. Keep its shape, typography, internal spacing, borders, shadows,
interaction states and responsive behaviour. Use Tailwind for page layout
and spacing between components. Use MedTracker's [theme](theming.md) for
brand colours, palettes and semantic tokens.

Check the rendered result against the [accessibility guidance](accessibility.md).
Check shared styles too. A page selector can change every button in a header
even when the template uses the standard button markup.

## Optional measurements

Show observations on the dates people recorded them. Leave gaps in charts.
Avoid daily targets, completion indicators and prompts to fill gaps. Reports
can state how many days contributed to an average. On Health overview, show
each measurement once, giving its dedicated tile priority over the summary.

## Choose actions

Before adding a control, say what the person needs to do and why existing
controls fall short. Check the signed-in screen, menus and fixed trays.
Remove redundant actions before restyling them.

Use [DaisyUI buttons](https://daisyui.com/components/button/) with native
sizes and geometry. Choose the treatment by the action's role in the task.

| Purpose | Treatment | Classes |
| --- | --- | --- |
| Main Save, Create or Confirm action | Primary | `btn btn-primary` |
| Edit or correct a record | Soft primary | `btn btn-soft btn-primary` |
| Cancel | Default | `btn` |
| Start deletion or removal | Soft error | `btn btn-soft btn-error` |
| Confirm a destructive action | Solid error | `btn btn-error` |
| Supplementary navigation presented as a button | Soft primary | `btn btn-soft btn-primary` |
| Low-priority utility action | Ghost | `btn btn-ghost` |

Avoid outline buttons unless specifically justified. Identify the affected
record in a delete confirmation. Verify keyboard cancellation and focus
return to the initiating button.

Use the native [card](https://daisyui.com/components/card/) structure,
including its body, title and action group where applicable. Give each card
at most one prominent primary action. For example, when **Mark done** leads
a task card, **Save note** stays secondary even though its label contains
“Save”. Keep status labels visually distinct from controls.

## Choose navigation

| Purpose | Pattern |
| --- | --- |
| Show the path to the current page | [Breadcrumbs](https://daisyui.com/components/breadcrumbs/) with native separators |
| Switch between related views | [Tabs](https://daisyui.com/components/tab/) |
| List destinations | [Menu](https://daisyui.com/components/menu/) |
| Group supplementary actions | [Dropdown](https://daisyui.com/components/dropdown/) |
| Go to one destination | Direct link |
| Provide primary mobile navigation | [Dock](https://daisyui.com/components/dock/) |
| Show progress through a multi-step process | [Steps](https://daisyui.com/components/steps/) |
| Page through results | [Join](https://daisyui.com/components/join/) with buttons |

Keep links for navigation and buttons for actions. Preserve accessible
names, current-page indications and the user's return destination.

## Personal weight charts

Show one person's weight per chart. Never compare people or add an
Everyone option. The large Health widget and Weight page share the
same ECharts history, with a separate heading link on the widget so a
slider gesture cannot open Weight. The compact widget has no chart.
Use the theme primary colour for a continuous three-reading average
and a faint line for individual readings when permitted. Keep the
latest reading separate from the average. Include a text alternative,
date inputs and an all-dates reset alongside the navigator.

## Recognise a recorded decision

An ADR, a passage in documentation or an explicit decision in code can
authorise an existing exception. Refer to the source and keep the exception
within its recorded scope. A decision for one screen does not authorise a
change to a shared selector that affects other screens.

A CSS rule, a screenshot or a repeated pattern alone shows what exists.
It does not establish that anyone chose it. Review undocumented departures
in focused stages. Avoid copying them into new work or redesigning unrelated
screens.

## Investigate upstream first

When a component falls short, including for accessibility, reproduce the
problem with the documented markup outside MedTracker's layout and theme.
If it disappears, investigate our markup, composition and shared styles.

If the problem persists, check current releases, known issues and proposed
fixes. Prefer an upstream fix for a reproducible library defect. Consider
the effect on other consumers and show the maintainer a minimal example
with synthetic data. Get explicit approval before contacting upstream or
submitting a change.

An accessibility failure needs a resolution. It does not automatically
authorise a local override. If waiting for upstream would leave a task
inaccessible, explain the impact and propose an accessible alternative.

## Make the case for an exception

Assume the native component is right. Before implementing a departure, give
the maintainer enough evidence to decide.

1. Describe the task someone cannot complete or the requirement the component
   fails to meet. Show the failure in the rendered UI where possible.
2. Identify the native component, variants and compositions tried. Explain
   why each falls short.
3. Report the upstream investigation and explain why a local change is
   necessary. Propose the smallest change, its scope, trade-offs and checks.
4. Wait for explicit approval. Record the requirement, alternatives,
   evidence, approved implementation, scope and authorising decision here
   or link to the record. For a workaround, state when to remove it.

Personal taste and consistency with an undocumented override are insufficient
reasons to depart from DaisyUI.

## Enforcement

Reviewers must block clear new violations. These include suppressing a native
component's styling, adding an undocumented override, hard-coding a colour
where a semantic token exists or testing incidental presentation. For
example, a test of a link destination should survive a change of button
variant. Keep checks for accessible names, focus, contrast and behaviour.

### Warning mode

Run `task ui:lint` before a change. It writes the latest findings to
`.task/ui-lint/report.json`. Use `task ui:report` for totals by rule.
After editing, run `task ui:lint:changed` to compare the working tree with
your local `origin/main`, or pass `BASE=<revision>` to compare with another
commit. This also refreshes the report. Use `task ui:test` to exercise the
tooling. These tasks do not need the application server or a database.

The first run downloads [daisyui-lint 0.2.1](https://github.com/calionauta/daisyui-lint/releases/tag/v0.2.1)
and verifies the archive checksum before caching the binary. The pinned
builds support macOS and Linux on x64 and ARM64. Its bundled class list
targets DaisyUI 5.7.x and the app uses 5.8.3. It can skip single-quoted
class attributes. Check the installed version before acting on a warning.

The automated check is advisory. Findings leave the check green. A tool
that fails to run or produces an unreadable report fails the check.
On a pull request, CI checks the base and candidate with the same rules,
summarises the differences and annotates new findings. This keeps the
existing backlog visible without repeating every warning inline.
The comparison matches by file, rule and message, allowing line numbers
to shift. Replacing one violation with an identical one elsewhere in the
same file can leave the count unchanged.

| Tool | What to check |
| --- | --- |
| Stylelint | Inspect changes to component geometry, colours and important declarations. Look for the native component or semantic token. |
| HTML ESLint | Check whether an outline action has a documented purpose. The Nunjucks preset recognises common Tera delimiters but can miss conditional classes or assigned variables. |
| daisyui-lint | Check retired classes, unknown modifiers and missing containers against the installed DaisyUI version. A conditional class or a parent in another template can confuse the scanner. |

Treat findings as leads. One token may trigger more than one rule. Check
the rendered result before removing a class. Resolve clear new violations.
For a false positive, explain what the scanner misread in the PR. For an
approved exception, cite the decision and its scope. Do not weaken the
configuration to silence a finding. The [remediation inventory](development/ui-remediation.md)
groups existing work by journey.

Manual review still blocks clear new violations. Switching automated checks
to blocking mode requires an explicit decision after reviewing the warnings.
