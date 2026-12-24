# Design system and theming

MedTracker renders Tera templates with Tailwind CSS and DaisyUI. Use shared
components and semantic theme tokens when changing the interface.

## Change your appearance

Open **Profile**, then **Appearance**. Choose **System**, **Light**, or
**Dark**, and choose a colour palette. System mode follows your device's
light or dark preference.

## Change the interface

- Start with the [UI guide](ui.md) for component choices and exceptions.
  Inspect the shared view and its callers in `assets/views/` before editing.
- `assets/static/css/app.css` is the application stylesheet entry point.
- `assets/static/css/themes.css` defines the palettes and maps their tokens
  to DaisyUI. Update matching light and dark variants together.

Use familiar DaisyUI components such as buttons, cards, inputs and alerts.
Use semantic classes such as `btn-primary`, `bg-base-100` and
`text-base-content` to carry meaning across themes. Keep visible keyboard
focus and use text alongside colour to communicate status.

For visible changes, check the signed-in workflow on desktop and mobile in
light and dark modes. Check contrast, focus, and any repeated controls. Save
review captures under `docs/screenshots/`.
