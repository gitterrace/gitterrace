# What we know about you

Almost nothing, and we would like to keep it that way. This site sets no cookies
and runs no analytics, and everything below is checkable rather than promised.

Effective: 14 November 2026

This policy explains which personal data is processed when you visit
gitterrace.dev, why, on what legal basis, who receives it, and what
rights you have.

## 1. Controller and contact

Full contact details are in the [Imprint](imprint.md). No data protection
officer is appointed, because Art. 37 GDPR and § 38 BDSG do not require one.
Write to the address in section 7 with any privacy question and it reaches the
person responsible directly.

## 2. The website

### 2.1 Visiting gitterrace.dev

This site is static. There is no login, no comment box, no newsletter form, and
no tracking of any kind. We do not run our own web server and never receive
access logs.

The site is hosted on **Cloudflare** (static assets on Cloudflare Workers).
Cloudflare processes the connection data your browser necessarily sends to
deliver a page and to defend against attacks: your IP address, the requested
URL, the referring page, your user agent, and a timestamp.

- **Purpose:** delivering this website and keeping it available and secure.
- **Legal basis:** Art. 6(1)(f) GDPR, our legitimate interest in operating a
  website that works and withstands abuse. A page cannot be served without your
  IP address reaching the server.
- **Recipient:** Cloudflare, Inc., our processor under a data processing
  agreement (Art. 28 GDPR).
- **Retention:** Cloudflare's own retention applies. We hold no copy and cannot
  query these logs.

### 2.2 Browser storage and cookies

This site sets **no cookies**, first- or third-party. It stores one preference
in your browser, and only when you trigger it:

| Key                | Storage      | What it is                      |
| ------------------ | ------------ | ------------------------------- |
| `site-theme`       | localStorage | The color theme you picked      |

It is not an identifier, it is not readable by anyone but your own browser, and
it is not transmitted anywhere. No consent banner is needed: § 25 (2) No. 2
TDDDG exempts storage that is strictly necessary to provide a service you
explicitly requested. You can clear it in your browser's site-data settings.

#### Live demo

The live demo at demo.gitterrace.dev is a static copy of the program's web
view. It sets **no cookies** and makes no network requests beyond its own
pages. It stores the preferences below in your browser, each only when you
change the setting it belongs to:

| Key                      | Storage      | What it is                                                                 |
| ------------------------ | ------------ | -------------------------------------------------------------------------- |
| `gitterrace-theme`       | localStorage | The color theme you picked (`light` or `dark`)                             |
| `gitterrace-keys`        | localStorage | `off` when you turned single-key shortcuts off                             |
| `gitterrace-send-target` | localStorage | The id of the "Send" target you used last                                  |
| `gitterrace-media-view`  | localStorage | How image diffs are shown (side by side or overlay)                        |
| `gt-viewed:<page>`       | localStorage | The files you marked viewed on one diff page, keyed by that page's address |

localStorage has no expiry: each key stays until you clear your browser's
site data for demo.gitterrace.dev, or until you undo the setting, which
removes it (theme back to "system", shortcuts back on, the last viewed mark on
a page cleared). The same reasoning as above applies: none of these is an
identifier, none is transmitted, and each is strictly necessary for a setting
you explicitly chose, so § 25 (2) No. 2 TDDDG exempts it from consent.

### 2.3 Fonts and other assets

Every font, script, image, and stylesheet is served from gitterrace.dev itself.
Nothing is loaded from Google Fonts, a CDN, or any other third-party origin.

### 2.4 Email to us

If you write to `support@gitterrace.dev` or `security@gitterrace.dev`, we
process your address and your message in order to answer you. Legal basis: Art.
6(1)(b) GDPR where your message concerns a contract or its initiation, otherwise
Art. 6(1)(f) GDPR, our legitimate interest in answering people who write to us.
We keep correspondence as long as needed to handle the matter, plus any
statutory retention period, and delete it afterwards. You can ask us to delete
it sooner at any time.

## 3. The program

Runs locally, sends nothing: no telemetry, no update check. Actions run your
programs.

## 4. Your rights

Under the GDPR you have the right to:

- **Access** (Art. 15): ask what data we hold about you and get a copy
- **Rectification** (Art. 16): have inaccurate data corrected
- **Erasure** (Art. 17): have your data deleted
- **Restriction** (Art. 18): have processing limited while a dispute is resolved
- **Data portability** (Art. 20): receive your data in a machine-readable format
- **Object** (Art. 21): object to processing based on legitimate interest, on
  grounds relating to your particular situation

Exercising any of these is free and needs no form: write to
**support@gitterrace.dev**. We answer within one month. Please do not open a
public issue for these requests, because they involve your own data.

## 5. Right to lodge a complaint

You have the right to lodge a complaint with a data protection supervisory
authority (Art. 77 GDPR): the one where you live, where you work, or where you
believe the infringement happened. You are not obliged to come to us first. The
authority competent for us, because we are established in Brandenburg, is:

Die Landesbeauftragte für den Datenschutz und für das Recht auf Akteneinsicht
Brandenburg<br /> Stahnsdorfer Damm 77<br /> 14532 Kleinmachnow<br />
[Website of the Brandenburg data protection authority](https://www.lda.brandenburg.de)

## 6. Changes to this policy

If we make material changes, we will update the effective date at the top of
this page and note the change in the release notes. We will not make changes
that retroactively reduce your privacy protections without clear notice.

## 7. Controller

The controller within the meaning of Art. 4 No. 7 GDPR is:

Timo Runge<br /> Schmiedegasse 14<br /> 14469 Potsdam<br /> Germany<br />
**support@gitterrace.dev**

## 8. Governing law

German law and the GDPR apply. Mandatory consumer-protection provisions of your
country of residence are unaffected.
