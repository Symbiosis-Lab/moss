# moss's Domain Connect template

`mosspub.com.website.json` is the record set moss asks an owner to add when they bring their own domain, in the form a DNS provider can apply for them. Where the provider has onboarded it, moss offers one link instead of a table to copy: the owner signs in to their own DNS provider, approves one screen, and the records are written.

## What it contains

| Type | Host | Value |
|---|---|---|
| A | `@` | moss's server, which redirects the bare domain to www |
| CNAME | `www` | `sites.mosspub.com`, moss's edge |
| CNAME | `_acme-challenge.www` | `%dcvtarget%`, the certificate-validation target Cloudflare assigns the hostname |
| TXT | `_cf-custom-hostname.www` | `%ownertoken%`, the ownership token Cloudflare assigns it |

These are the records `moss domain link` prints. `the_template_asks_for_the_records_moss_asks_for` in `crates/moss-desktop/src/domain/connect/provider_tests.rs` holds the server's address to `MOSSPUB_VPS_IP`, and seta's `src/services/domain-connect.ts` builds links only while its own address and edge match the template. If either changes, this file changes with it and is submitted again, because each provider holds its own copy.

## Why it is signed, by seta

Two values are minted by Cloudflare per hostname, so whoever builds the apply link supplies them. A signature is what stops a stranger from sending an owner a link that points `_acme-challenge.www` at their own infrastructure, and Cloudflare checks one on every template regardless (its Domain Connect reference: "always checks for signature"). Version 1, two fixed A records with no variables and no key, was merged upstream and never served by any provider.

The private key cannot ship in the app or the CLI, where anyone could extract it. The hosting service holds it, reads the two values from Cloudflare itself, and returns the signed link from `GET /api/domains/:host/connect`; the public key is TXT at `_dck1.domainconnect.mosspub.com`.

## Submitting it

Providers do not discover templates; each one deploys the templates it chooses from [github.com/Domain-Connect/Templates](https://github.com/Domain-Connect/Templates). Check this file with `dc-template-linter -merge-or-fail` and `dc-template-linter -tolerate warn`, the two checks the Templates repo runs; both must exit 0, and the first is its condition for merging without a reviewer. The Templates repo also requires a test run in its online editor, linked from the PR. `txtConflictMatchingMode: All` lets a re-link replace the old ownership token; `-cloudflare` reports it as unsupported because Cloudflare ignores the field and always replaces the records at a host, which is the same outcome. Then open the PR there, and once it is merged email domain-connect@cloudflare.com with the template link, the public-key TXT name, an SVG logo, the default proxy status (DNS only) and our account ID, asking for the template to be enabled for that account first. Until a provider answers 200 for `GET {urlAPI}/v2/domainTemplates/providers/mosspub.com/services/website`, no link is offered and owners see the records table, as they do today.
