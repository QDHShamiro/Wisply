# Launch: leftovers, security, speed and code

## Contents
- Leftovers and head tags
- States and legal pages
- Security holes of vibe-coded apps
- Speed and load
- Tells of AI-written code
- What not to flag
- Done when

The full lists: `wisply slop rules launch`, `wisply slop rules sec`, `wisply slop rules speed`,
`wisply slop rules code`. A live site: `wisply slop <domain> --perf`.

## Leftovers and head tags

- Title is "<Product> - <what it does>", 50 to 60 characters; a meta description of 120 to 160 characters.
- Favicon (`favicon.ico` or `icon.svg`) and a 180x180 apple-touch-icon; no `vite.svg` or the framework logo.
- Open Graph: `og:title`, `og:description`, a 1200x630 `og:image`; `twitter:card` set.
- `<html lang>` set; one `h1`; a canonical URL; `robots.txt` and `sitemap.xml`.
- No lorem ipsum, "Acme", "Your Company", `placeholder.svg`, `example.com` links, `localhost` URLs, test keys.
- The copyright year is current; links in the footer go somewhere.

## States and legal pages

- Every list has an empty state, every load a loading state, every save an error state with a way out.
- A 404 page in the site's design.
- Forms: labels, inline errors, a disabled button while sending, a clear success message.
- German or EU sites: Impressum and Datenschutzerklärung reachable from every page; cookie consent before tracking;
  no Google Fonts loaded from Google without consent.

## Security holes of vibe-coded apps

| Hole | Fix |
|---|---|
| API keys in client code, the bundle or the repo | server env variables; rotate every key that was exposed |
| Supabase tables without RLS, `service_role` in the browser | RLS on every table, policies on `auth.uid()`; the service key only on the server |
| Firebase rules in test mode (`allow read, write: if true`) | rules that check `request.auth.uid` and the document owner |
| the server trusts ids from the client (IDOR) | check that the user owns every id they send |
| webhooks without signature checks | verify the provider's signature and the timestamp |
| no rate limit on login, sign-up, AI calls and mail | per-IP and per-user limits; a spend cap on paid APIs |
| open CORS (`*`) with credentials | an allow list of origins |
| `.env`, `.git` or source maps public | block them at the server; `wisply secure <domain>` checks |
| missing security headers | CSP, HSTS, `X-Content-Type-Options`, `Referrer-Policy`, frame protection |

Attack tests (`--attack`) only run on domains the owner added with `wisply secure allow`, and only read.

## Speed and load

- Start page under 300 KB of JavaScript (compressed); split routes; no full icon or chart library for one icon.
- Images with width and height, lazy below the fold, WebP or AVIF, sized for the slot.
- Hashed files cached for a year (`Cache-Control: public, max-age=31536000, immutable`); HTML revalidated.
- Text compressed (Brotli or gzip); fonts subset and preloaded, `font-display: swap`.
- Server time to the first byte under 600 ms; no request waterfall on load.
- Database: no N+1 queries, an index on every filtered or joined column, pagination on every list, only the columns
  you need.

## Tells of AI-written code

- Comments that repeat the code, "// Example usage", "TODO: implement", banners per function.
- Swallowed errors (`catch {}`), `console.log` left in, `any` everywhere, `as unknown as`.
- Fake or hard-coded data where a call belongs; mocks shipped to production.
- Packages that do not exist or barely exist (slopsquatting); check new names in the registry.
- Wrapper functions around one call, three layers for one feature, dead code from earlier attempts.
- Tests that assert nothing or only that a mock was called.

## What not to flag

- A gradient, purple or dash that is part of the brand (note it in `.slopignore`).
- Generated files, vendored code, migrations, lock files and fixtures.
- Test keys in test files that are clearly fake and never reach a build.
- An AI label, C2PA credentials or an AI author field: they stay.

## Done when

- [ ] `wisply slop` shows no high or medium in `launch`, `sec`, `speed` and `code`.
- [ ] `wisply slop <domain> --perf` has no high; with the domain allowed, `--attack` has no high.
- [ ] Every hole in the table above is closed; `wisply secure` and `wisply secure <domain>` show no high.
- [ ] Every exposed key was rotated, not only removed.
- [ ] Legal pages, the 404 page and the empty, loading and error states were looked at.
