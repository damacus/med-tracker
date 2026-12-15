# Manual accessibility smoke-test checklist

Use this checklist for a quick, manual screen-reader and keyboard pass over a
release candidate. It complements (and does not replace) the automated browser
checks.

## Automated blocking harness

Run the deterministic accessibility/responsive journey matrix locally with:

```fish
rtk task test:browser FILTER=accessibility_level_a
```

The filter selects the Rust Playwright accessibility journeys. See the
[accessibility audit](accessibility.md#current-rust-level-a-audit) for
coverage and evidence paths.

## Supported test combinations

Run at least one desktop combination for each release candidate. Keep the
browser and assistive technology on their current stable release channels;
record the exact versions in the result below when reporting a finding.

| Browser channel | Operating system | Screen reader | Keyboard |
| --- | --- | --- | --- |
| Chrome stable | Windows 11 | NVDA stable | Standard PC keyboard |
| Edge stable | Windows 11 | Narrator | Standard PC keyboard |
| Safari stable | macOS current | VoiceOver | Mac keyboard |
| Firefox stable | Windows 11 | NVDA stable | Standard PC keyboard |

If a combination is unavailable, record the substitute and why. Test at the
responsive width used by the journey (desktop and, where relevant, mobile).

## Before starting

- [ ] Use only synthetic data. Do not enter real names, dates of birth,
      addresses, NHS numbers, medication identifiers, or health notes.
- [ ] Use the repository's fixture or test account and the password documented
      in `docs/testing.md`. Never copy production data into a test environment.
- [ ] Turn off browser extensions that alter accessibility output unless the
      extension is the subject of the test.
- [ ] Reset zoom to 100%, then repeat one journey at 200% zoom if the change
      affects layout or responsive behavior.
- [ ] Start a fresh session and verify that the screen reader announces the
      page title and initial heading.

## Keyboard and screen-reader baseline

- [ ] Navigate with `Tab` and `Shift+Tab` only. Every interactive control has a
      visible focus indicator, and focus order follows the visual and reading
      order without jumping into hidden content.
- [ ] The first useful stop is a skip link or the main navigation; activating
      it moves focus to the main content landmark.
- [ ] Use screen-reader landmark navigation to find one `main`, the primary
      navigation, and any complementary or footer regions. Landmark names are
      unique and useful.
- [ ] Use heading navigation. There is one clear page heading and the heading
      levels describe the page structure without skipped levels.
- [ ] Every form control has an announced, associated label, instructions, and
      required state. Error text is announced and tied to the invalid control.
- [ ] Buttons, links, menu items, tabs, comboboxes, and dialogs announce their
      role and state. Do not rely on colour, position, or an icon alone.
- [ ] Press `Enter` or `Space` on the focused control as appropriate. Do not
      require a pointer gesture or a keyboard chord that the UI does not name.
- [ ] In dialogs and menus, `Tab` stays within the active surface when a trap is
      intended; `Escape` closes it. Focus returns to the button or link that
      opened it, and the page behind it is not reachable while it is modal.
- [ ] When an action updates content asynchronously (save, search, dose
      recording, inventory, or notifications), the status/result is announced
      once, focus remains sensible, and the update does not steal focus.

## Critical journeys

For each journey, complete the keyboard and screen-reader baseline checks above
and record any failure with the exact route and control name.

- [ ] **Sign in and account security:** sign in, handle a validation error,
      recover from an invalid submission, and exercise the available passkey or
      two-factor prompt. Verify focus after the error and after closing a dialog
      or prompt.
- [ ] **Navigation and dashboard:** move through desktop navigation and the
      mobile menu, open and close the menu with the keyboard, then reach the
      dashboard. Verify menu focus restoration and that current-page state is
      announced.
- [ ] **People and medicines:** add or edit a synthetic dependent, add a
      medicine using the finder, and submit both valid and invalid forms.
      Check labels, validation summaries, combobox announcements and focus on
      the first invalid field.
- [ ] **Schedules and dosage:** from a person's treatments, open **Add
      schedule**. Select a medication and dose, change the schedule type, and
      check that the relevant fields and validation errors are announced.
- [ ] **Record a dose:** open the dashboard dose dialog, dismiss it and reopen
      it before recording. Verify focus return and the result announcement.
      On the medication details page, exercise the past-dose form.
- [ ] **Medication stock and refill:** adjust stock, refill or reorder a
      medication, and handle an error response. Verify status messages and that
      controls remain keyboard reachable after the update.
- [ ] **Search and reports:** run global search and open a report using only the
      keyboard. Verify result headings, empty/loading states, filters, and any
      live-region announcement.
- [ ] **Household administration:** as the fixture administrator, open
      **Users**, filter the invitation list and open and dismiss a cancellation
      dialog. Verify focus return, labels and error messages. Open the security
      audit and check table headers and pagination.

## Result record

Complete this block for every pass. Attach evidence only after removing or
redacting any personal or health information.

- **Tester:**
- **Date (UTC):**
- **Environment/URL:** (local, CI preview, or hosted test tenant)
- **Browser and OS:**
- **Screen reader and version:**
- **Viewport/zoom:**
- **Journeys covered:**
- **Result:** pass / pass with findings / blocked
- **Evidence:** screenshot, screen-reader transcript, or short recording path
- **Findings:** route, control, expected result, actual result, and severity
