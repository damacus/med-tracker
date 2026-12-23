# Account security reads

Task 2.5 keeps the eight account security GETs unchanged. The signed-in tests on `f986a2117` measured one request per case through the application with restricted PostgreSQL credentials and disposable fixtures. Each count is also the regression ceiling.

| GET under `/account/security` | Database callbacks |
| --- | ---: |
| Base and `/keys`, each redirecting to `/profile#security` | 10 each |
| `/email`, `/password`, `/passkey`, `/totp` | 10 each |
| `/provider/link`, local provider configured / unavailable | 10 / 5 |
| `/email/pending` | 5 |
| `/keys?profile_flow=keys` fragment, one / ten eligible households | 31 / 31 |

The 31 callbacks cover a direct fragment request to `/account/security/keys?profile_flow=keys`. The Add API key link opens `/profile?panel=keys`, which this test does not measure.

The direct fragment exceeds the 25-call target. It loads the account frame and separately checks the authoritative Better Auth session and security policy before selecting eligible households in one query. The picker excluded a suspended membership at both sizes. Keep these live checks and track shared frame work with the profile changes. The fragment is an alternative to the plain keys redirect, so the two counts do not add together.

Anonymous and deactivated sessions must redirect to login on protected routes. The pending-email notice remains public and the disabled provider returns 404. The tests exclude `/account/security/provider/confirm` because it can complete an operation and return cookies or a one-time secret.

These are request callback counts with zero failed queries. They exclude redirect destinations and establish neither database time, browser latency nor concurrent capacity. This test-only change claims no runtime improvement.
