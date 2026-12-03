# AI provider terms

Read on 3 December 2026. **Not legal advice.** A lawyer must check this before any public launch.

## Answer first
- Gemini is technically available to us: Bangladesh is on its region list.
- **The free Gemini tier is not suitable for real users.** Use it only with fake test data.
- The paid Gemini tier is a **candidate**, not approved. Two lines in its terms need a clear reading (below).
- OpenAI is the strongest backup on the terms we read.

## Gemini ([terms](https://aistudio.google.com/docs/terms), in effect since 23 March 2026)

| Topic | What it says | What we do |
|---|---|---|
| Commercial use | For developers building "for professional or business purposes, not for consumer use" | **Ask Google or a lawyer** |
| Apps for users | Lets us "make API Clients available to users" in available regions; API Clients include websites and apps | Suggests user-facing apps are expected; confirm |
| Age | API users must be 18+. Apps must not be aimed at, **or likely to be used by**, under-18s | 18+ rule at sign-up; ask if that is enough for a general assistant |
| Free-tier data | Used to improve Google products; people may read it; no personal data allowed | No real users |
| Paid-tier data | Not used to improve products; data processing addendum applies; logged for a limited, unstated time to detect abuse | Say so in our privacy policy |
| Stored chats | Interactions API stores by default: 55 days paid, 1 day free | Always `store: false` |
| Regions | [List](https://aistudio.google.com/docs/available-regions) includes Bangladesh. EEA, UK and Switzerland: paid only | Launch in Bangladesh only |
| Competing models | May not build models that compete | We build an app, not a model; never train on output |
| Medical | No clinical use or medical advice | Say so in our terms |
| Google Search results | Special display and storage rules | Feature stays off |
| Attribution | May be required | Keep room for it in the interface |

Not read: the Google APIs Terms these terms include, and the data processing addendum.

## Alternatives

| Provider | Bangladesh | End-user apps | Trains on our API data | Watch out for |
|---|---|---|---|---|
| **OpenAI** | [Listed](https://developers.openai.com/api/docs/supported-countries) | Allowed: "make Customer Applications available to End Users" ([terms](https://openai.com/policies/services-agreement/)) | No, unless we agree | Minors need parent or guardian consent |
| **Anthropic** | [Listed](https://www.anthropic.com/supported-countries) | Allowed: products for our "customers and end users" ([terms](https://www.anthropic.com/legal/commercial-terms)) | No | Also says "not for consumer use" |
| **xAI** | Unknown | Unknown | Unknown | Pages could not be read; do not plan on it |
| **Vertex AI** (Gemini through Google Cloud) | Not confirmed | Not confirmed | Not confirmed | Under-18 limit appears here too; terms only partly read |

Not read: these providers' data addendums and usage policies.

**Backup order:** OpenAI, then Anthropic. Moving to either means an adapter, catalog rows and a key. Prompts also need re-testing.

## Launch gates
Each must be "yes" before that step.

| Step | Gate |
|---|---|
| Any real person in beta | Paid tier; 18+ rule; privacy policy; spending caps on |
| Public launch in Bangladesh | Written reading of the two Gemini lines; local law review (data, consumer, electronic services) |
| Each new country | Provider region, privacy law and age rules reviewed; country added to the allowlist |

**Default is closed.** `ALLOWED_COUNTRIES` starts as `BD`, from Phase 2. Location checks by IP are not exact, so users also state their country.
