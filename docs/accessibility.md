# Accessibility Guidelines

This document defines the accessibility standards and development guidance for
MedTracker.

## WCAG 2.2 Compliance Target

MedTracker aims for **WCAG 2.2 Level AA** compliance.

## Target Size Requirements (SC 2.5.8)

### Minimum Requirements

Use a target at least 24×24 CSS pixels unless one of the WCAG 2.5.8
exceptions applies. Aim for 44×44 CSS pixels on touch controls.

In Tera views, choose a native DaisyUI size and measure the rendered target.
For example, a larger Save button can use the native large variant.
Give controls without visible text an accessible name.

```html
<button class="btn btn-primary btn-lg" type="submit">Save</button>
```

Existing explicit minimum dimensions for compact controls remain a recorded
accessibility decision. Check the target before removing them. If native
sizes and spacing cannot meet a requirement in new work, follow the
[UI guide's upstream investigation and exception process](ui.md#investigate-upstream-first).

### Spacing Requirements

When targets are undersized, ensure adequate spacing:

- Check the rendered layout. A 24px diameter circle centred on an undersized
  target must avoid other targets and the circles around other undersized targets.

### Exceptions

See the [WCAG criterion](https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum.html)
for the full set of exceptions, including equivalent controls, inline links,
unmodified browser controls and essential presentation.

## Testing

### Manual Testing

1. Draw a 24px diameter circle centered on each target
2. Verify circles don't intersect other targets
3. Test with touch devices to verify usability

### Automated Testing

Use browser dev tools to measure element dimensions:

```javascript
// In browser console
document.querySelectorAll('button, a, [role="button"]').forEach(el => {
  const rect = el.getBoundingClientRect();
  if (rect.width < 24 || rect.height < 24) {
    console.warn('Undersized target:', el, rect.width, rect.height);
  }
});
```

## References

- [WCAG 2.5.8 target size (minimum)](https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum.html)
- [WCAG 2.5.5 target size (enhanced)](https://www.w3.org/WAI/WCAG22/Understanding/target-size-enhanced.html)
- [Technique C42 for minimum height and width](https://www.w3.org/WAI/WCAG22/Techniques/css/C42)

## Current Rust Level A audit

The Rust browser audit covers selected English journeys at desktop
(1440×1000) and mobile (390×844) sizes. It uses pinned axe-core 4.14.0 with the
`wcag2a`, `wcag21a` and `wcag22a` tags, rendered accessibility-tree snapshots and
browser keyboard interactions. Each requested page must return a successful
HTTP response at its expected URL, so an authentication redirect cannot stand
in for the intended page.

The audit identified two failures of SC 2.5.3, Label in Name: the account
control's accessible name omitted the visible person's name, and the household
chooser's name inserted the household name between the visible words “Open
household”. The corrections preserve those visible words in the accessible
name. A separate punctuation-only difference on the household switcher is not
a normative failure: W3C's [Label in Name guidance](https://www.w3.org/WAI/WCAG22/Understanding/label-in-name.html#punctuation-and-capitalization)
states that punctuation and capitalisation differences do not affect this
criterion. Removing that redundant label lets the visible text supply the name.

Page scans cover sign-in, signup and password recovery request forms, household
choice, dashboard, inventory, medication creation and detail, people, treatments,
schedule creation and profile. The signup and password recovery scans do not
complete email verification, reset confirmation or credential enrolment.
Keyboard checks exercise skip-link activation,
the invalid-login alert, mobile menu opening and Tab navigation, Escape and
focus return, the search shortcut and dismissal, and opening and dismissing the
dose dialog without recording a dose. The lower navigation check also verifies
account-dialog focus return and uses a deliberately mismatched label as a
negative control to confirm the repaired rule stays active.

Axe marks the hidden dialogs' `aria-controls` references for manual review.
The keyboard checks confirm that those targets exist as native dialogs and
exercise opening, dismissal and focus return for the account and mobile menu.

Run the focused checks with:

```fish
rtk task host:test:browser FILTER=accessibility_level_a
```

JSON findings, including axe items requiring manual review, and accessibility
snapshots are written to `tmp/accessibility-level-a/`. Screenshots of navigation,
the chooser, login error and dose dialog are written to
`docs/screenshots/accessibility-level-a/`. Application changes still require
`rtk task ci`; documentation changes require `rtk task docs:build` and
`rtk git diff --check`.

Reports named `negative-control-*` deliberately contain the mismatched-label
finding. They prove the detector works and are not application audit failures.

These checks do not establish WCAG conformance. VoiceOver, speech control and
the remaining journeys have not been verified by this audit. Axe cannot
determine every Level A requirement, and its incomplete results need human
assessment. AA and AAA assessment is outside this change; the wider Level AA
target above remains separate.
