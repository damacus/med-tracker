# Stock and dosage pages

These six signed-in GETs in task 2.3 now share admission with their layout. The order form needs only the visible parent. Adjustment and dosage edit retain their canonical versions. Before rendering, verify the actor, displayed medication IDs, selected stock location when applicable, and every displayed option and parent pair. Preserve the existing HEAD fallback, stock mutation, audit and replay behavior.

| Full request | Before | After |
| --- | ---: | ---: |
| Stock check | 112 | 22 |
| Adjustment | 109 | 22 |
| Order | 109 | 19 |
| Dose options | 119 | 23 |
| New option | 113 | 20 |
| Edit option | 119 | 23 |

Each value is the number of instrumented database callbacks for one warmed GET. The counts matched for both sizes, one and ten options with additional stock, on restricted disposable PostgreSQL 18. The baseline was `0c9e000a6`. The tests fail on any callback error, content mismatch, growth or count over 25. The original returned a pending form after a permission change or moving a dosage to another parent. The regression tests require denial and also check role differences, unlinked stock and a medication in a different household.

These counts exclude submission and any follow-up navigation. The full release timing and capacity comparison awaits completion of the authenticated page sweep and a quiet machine.
