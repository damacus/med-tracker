# Medication management, locations and preview

The signed-in GETs in this part of task 2.3 share page admission and verify each page's subjects before disclosure. Location detail checks the location even when empty and confirms displayed stock still belongs there. The wizard verifies current guardian eligibility before disclosing dependent dose times. Lookup checks the visible records used for enrichment. Preview rechecks the actor, stock, exact treatment and applicable shared approval without recording a dose.

| Full request | Before | After |
| --- | ---: | ---: |
| Location detail | 115 | 21 |
| New location | 106 | 19 |
| Edit location | 111 | 21 |
| New medication | 120 | 23 |
| Edit medication | 115 | 24 |
| Move medication | 115 | 24 |
| Finder, both aliases | 109 | 20 |
| Workflow, both aliases | 117 | 20 |
| Local barcode lookup | 44 | 24 |
| Dose preview | 50 | 19 |

The baseline was `0c9e000a6`. Each value is the callback count for one full authenticated request on a restricted PostgreSQL 18 fixture. In the management tests the count matched with one and eleven locations and medicines. In the lookup tests the count matched before and after adding twelve unrelated medicines. Each alias was measured separately. The tests assert zero failed callbacks and verify content and effects. The optional external food provider was disabled.

The original continued to return pending content after changes to role or treatment. A first attempt also rendered deleted locations and stale dose-time profiles and took 27 calls on medication creation. The final checks withhold those records and the creation page shares the guardian checks with the workflow. Tests include membership and capacity changes, relationship loss, selected dose revision changes, portable identifiers and both offsets in a repeated local hour.

These fixtures do not measure provider traffic, writes, elapsed time, database commands or concurrent capacity. The matched release comparison remains deferred until the wider sweep and quiet-host requirements are met.
