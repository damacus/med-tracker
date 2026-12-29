# ADR 0038 — Keep a reviewed monitor photo with a blood pressure reading

27 December 2026 · Accepted direction

## Context

People and carers want to check a transcription against the display, including
when attending hospital. A full camera image may reveal a bystander or location.
A plausible digit recognition error can change the recorded observation.

## Decision

Process the image in the browser. When the display is recognised, show the
suggested crop alongside editable readings immediately. Ask the recorder to
identify the monitor's pressure unit before suggesting systolic or diastolic
values. Suggest pressure only when the recorder selects mmHg. For kPa or an
unknown unit, keep the crop available and leave pressure entry to the recorder.
Offer **Adjust crop** for corrections. If no display is found, ask the recorder
to frame it first.
For angled three-row displays with smaller pulse digits, locate the four
corners and straighten the display. Compare each segment with its surroundings
to account for shadows. Require agreement across detection passes before
using this layout to suggest values. Keep the contrast analysis out of the
reviewed image.
The recorder checks the values and chooses what to keep. Send only the reviewed
crop on save. Leave the observation time under the recorder's control.
The server limits and re-encodes the JPEG without camera metadata.

Store one photo per reading in a separate PostgreSQL table. This costs database
space but keeps the photo, reading, audit and retry effects in one transaction.
Follow [reading identity and deletion](0025-manual-weight.md). A correction
retains the photo. Deletion purges it. A retry cannot recreate it.

Apply the reading's live household and [personal history](0023-personal-care-history-and-guardian-access.md)
rules to each view. Offer photos only by explicit choice on the measurement
PDF for the selected readings. Check access and versions after rendering and
audit waits. Exclude photos from sync, CSV and portability packages.

## Consequences

A restored package retains the values without the photo. Once shared, a PDF
cannot be recalled. Limit a PDF to 30 photos and 15 MiB of image data. For
larger sets the recorder can select a shorter date range.
