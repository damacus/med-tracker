# Mail setup

MedTracker uses SMTP to deliver account verification, recovery and household
invitation emails. Complete this setup before registering the first owner on a
self-hosted installation.

## Production settings

| Variable | Purpose |
| --- | --- |
| `MEDTRACKER_SMTP_ENABLED` | Set to `true` to enable SMTP. |
| `MEDTRACKER_SMTP_HOST` | SMTP server hostname. |
| `MEDTRACKER_SMTP_PORT` | Defaults to `587`. The packaged configuration uses STARTTLS. |
| `MEDTRACKER_SMTP_USER` | SMTP username. |
| `MEDTRACKER_SMTP_PASSWORD` | SMTP password or provider credential. |
| `MEDTRACKER_MAIL_FROM` | Sender address, optionally with a display name. Use a sender authorised by your provider. |
| `MEDTRACKER_PUBLIC_ORIGIN` | Public HTTPS origin used in links. |

Put SMTP settings in the private `.env` used by the
[production Compose overlay](operations/loco-cutover-runbook.md#docker-compose).
Set `MEDTRACKER_PUBLIC_HOST` there. Compose passes it to the application as
both public-origin settings.

For [Helm](operations/loco-cutover-runbook.md#helm), put SMTP settings in the
`med-tracker-integrations` Secret used by web, worker and scheduler. Set both
public-origin variables in your runtime values. Keep SMTP and
database credentials out of committed values files.

## Verify delivery

1. [Register the first owner](operations/loco-cutover-runbook.md#first-sign-in)
   and confirm the verification email arrives.
2. Sign in and send a household invitation to a test address you control.
3. Check the sender and recipient and confirm the link opens on the public
   HTTPS origin.
4. If mail is missing, check the provider's delivery logs and the application's
   web and worker logs for connection, authentication or TLS errors. A
   successful queue submission only confirms that the job was queued.

## Local development

Enable the private Mailpit inbox for the Docker development stack:

```fish
env MEDTRACKER_CAPTURE_MAIL=true task dev:up
```

In Docker, find the Mailpit container for this checkout's development stack
and open its published loopback port for container port 8025. The default
development and test configuration leaves mail capture disabled.
