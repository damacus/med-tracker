# Profile, household selection and avatars

| Full request | Before | After |
| --- | ---: | ---: |
| Profile / explicit household | 206 / 184 | 70 / 68 |
| Profile without household access | 87 | 43 |
| Profile flow / dialog | 110 / 110 | 31 / 11 |
| Add API key, full / dialog | 122 / 122 | 43 / 23 |
| Add API key with household, full / dialog | 105 / 105 | 35 / 35 |
| Push configuration | 27 | 14 |
| Account avatar / person avatar | 28 / 66 | 20 / 47 |
| Home / active chooser / switch / revoked home / empty chooser | 16 / 16 / 16 / 16 / 22 | 16 / 16 / 16 / 16 / 22 |

The restricted PostgreSQL 18 tests measured database callbacks on one request per case per revision, with baseline `f986a2117`. The home and household chooser paths are unchanged controls. These counts do not establish latency, database time or capacity. The full release comparison remains pending.

The profile retains separate Better Auth, platform access, notification and household checks. The person avatar reopens access after storage and checks the current attachment. These paths can exceed the 25-call goal. The tests set individual limits and require zero failed callbacks.

The first candidate could render a revoked household or an old Gravatar URL. A further test showed that changes during the support lookup still reached the response. The platform read now precedes final account and household verification. The tests cover session expiry, removal of a household and withdrawal of consent during the request.
