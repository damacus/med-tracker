# Optional integration configuration

Store credentials in your deployment secret store. Enable integrations
according to the deployment's privacy policy and exercise each one in an
isolated environment with synthetic data.

## NHS dm+d release data

Import the NHS release ZIP into the local catalogue and configure a private
object store for upload archives. See
[NHS dm+d and medication lookup](../nhs-dmd-integration.md) for the steps.

## Open Food Facts

The scanner can look up dietary supplements by exact barcode using the
public Open Food Facts API. The request sends the product code and identifies
MedTracker using the application version and an operator contact address.

| Setting | Purpose |
| --- | --- |
| `OPEN_FOOD_FACTS_ENABLED` | Defaults to `true` in development and production. |
| `OPEN_FOOD_FACTS_CONTACT_EMAIL` | Contact address in the HTTP user agent. Set this to a monitored address. |

## AI medication suggestions

Set `MEDTRACKER_AI_MEDICATION_HELP_ENABLED=true` and
`MEDTRACKER_AI_MEDICATION_HELP_MODEL` to a model supported by your provider.
Use a provider key from the following list.

| Provider | Key setting |
| --- | --- |
| OpenAI | `OPENAI_API_KEY` |
| Anthropic | `ANTHROPIC_API_KEY` |
| Google Gemini | `GEMINI_API_KEY` |
| OpenRouter | `OPENROUTER_API_KEY` |

When more than one provider key is set, choose one explicitly with
`MEDTRACKER_AI_MEDICATION_HELP_PROVIDER` (`openai`, `anthropic`,
`gemini`, or `openrouter`). You can also use
`MEDTRACKER_AI_MEDICATION_HELP_API_KEY` with an explicit provider.

The household needs an eligible plan and must explicitly enable
[AI suggestions](../ai-suggestions.md). Submitted medication details and
trusted public source text can reach the provider. Verify that the deployment
has approved that processing before enabling the integration.

## OpenID Connect

Use [OpenID Connect setup](../oidc-setup.md) for an optional sign-in provider.
Verify browser sign-in and the mobile return separately when both apply.
