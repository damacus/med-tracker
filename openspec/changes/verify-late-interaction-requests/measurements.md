# Late request detection

Using main `63c4e54fb`, ticket 832 reproduced a false pass when a synthetic second GET arrived after the expected callback evidence. Ticket 834 isolated the original completion logic. Ticket 836 repeated the same observer-channel experiment with a 150 ms wait after trace completion. Each case ran ten times. A notification after successful evidence lookup scheduled the incoming event. The clean control sent no additional event.

| Case | Rejected before | Rejected after | Median completion before | Median completion after |
| --- | ---: | ---: | ---: | ---: |
| Clean | 0/10 | 0/10 | <1 µs | 151.96 ms |
| GET after 25 ms | 0/10 | 10/10 | <1 µs | 27.28 ms |
| GET after 75 ms | 0/10 | 10/10 | 2 µs | 77.46 ms |

These timings cover the test observer after evidence becomes available. The synthetic result supplied 25 callbacks and no navigation. This measures detection and test overhead only. The experiment did not count real duplicate traffic or measure server latency. The permanent regression injects a GET after the evidence callback signals readiness, without relying on two racing timers. The final helper also retains immediate rejection of queued events while waiting for evidence. The streamed dashboard dose journey checks the same 150 ms interval after verifying the rendered dose and stock. Evidence timeouts and closed channels fail the test. Later work beyond 150 ms still requires an explicit readiness condition. Redirect budgets and separate streamed-body callback checks remain unchanged.
