# Person forms and dashboard fragments

The `care_api` filter `remaining_form_read` boots the application with the
restricted runtime login against disposable PostgreSQL. Each count covers
one signed-in GET through response rendering, including session middleware.
The tests require zero failed database callbacks.

| Household GET | Baseline callbacks | Candidate callbacks |
| --- | ---: | ---: |
| `people/new` | 105 | 17 |
| `people/{id}/edit` for self | 112 | 20 |
| `dashboard` with the fragment header | 54 | 25 |
| `dashboard/dose-form` from the panel link | 39 | 24 |

The baseline at `f986a2117` and candidate used one sample per row each. The fixture includes
an adult, a minor and a medication assignment. These are request callback
counts. They do not establish database time, browser latency or capacity.

The person forms distinguish household creation permission, self management
and declared guardian authority. Editing uses the selected participant,
locked declarations and a final check of eligibility, roster and portrait
consent. Tests cover form values, CSRF, guardian attestation, successful
editing under a declaration, withdrawal of the carer link mid-request,
denial across households, role loss and absence of person or audit changes.

The panel uses the full dashboard read with the fragment template. The dose
dialog keeps source selection, stock eligibility and occurrence validation.
The dialog uses the eligible rows in their original order and rechecks
product identity, dose, supply, location, participant, source revision,
session and membership before rendering. A member must still have a link
from each alternative to the selected person. Separate tests change dose
strength, deplete a stock item or move its assignment to another person
after eligibility selection. The tests follow the emitted URL,
check the selected person, stock, CSRF and client UUID, and verify that
opening the dialog does not record a dose. On the baseline, suspending the
minor during panel loading still exposed their data, and changing the
viewer's permission version while loading stock still returned the dialog.
