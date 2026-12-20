# Tasks

## 1. Browser coverage

- [x] 1.1 Cover the five switches, four reminder times and saved state.
- [x] 1.2 Cover CSRF, invalid times, person and household isolation, and revocation.
- [x] 1.3 Cover five locales, keyboard submission, error focus and screenshots at desktop and mobile widths.
- [x] 1.4 Reproduce the obscured error and verify the scroll margin with a synthetic Chromium form at both widths.

## 2. Verification

- [ ] 2.1 Run the notification journeys through `task test:browser FILTER=profile_notifications` or the full hosted browser suite.
- [ ] 2.2 Inspect the saved and invalid states in light and dark themes at desktop and mobile widths.
- [ ] 2.3 Run the application and documentation checks in CI.
- [x] 2.4 Validate this OpenSpec change in strict mode.
