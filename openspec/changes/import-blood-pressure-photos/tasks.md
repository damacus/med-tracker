## 1. Delivery

- [x] 1.1 Verify capture controls, crop, recognition and manual fallback with synthetic displays.
- [x] 1.2 Verify atomic retention, history access, deletion and retries.
- [x] 1.3 Verify opt-in PDF and races.
- [x] 1.4 Verify CI, screenshots and independent candidate review.
- [x] 1.5 Verify the restricted upgrade from 0.6.22.

## Evidence

Full CI passed on ticket 689 in a copy excluding two unrelated edits to
weight tests. The signed-in browser journey on ticket 686 covered keyboard
adjustment, confirmation after edits, saving and viewing the stored crop.
Independent security and UI reviews cleared the changes after fixes.
The [screenshots](../../../docs/screenshots/reading-photos/) cover desktop
and mobile in light and dark themes. Recognition tests use synthetic
displays, including uneven lighting, barred sevens and a smaller pulse.
A signed-in mobile Chrome test used the camera file chooser with five whole
monitor photos and the complete photo preview extracted from an app screenshot.
All six opened review with all three values matching the display, without
manual framing. Four shots showed the same reading at different angles and
lighting levels. Requests were blocked before file selection. No readings
were saved or personal images added to the repository. Physical camera
capture and accuracy across monitor models remain unverified.

The restricted upgrade from the published 0.6.22 image passed all 133
assertions on arm64. The local verification image used reduced compiler
optimisation for the application after the standard Docker build stalled.
