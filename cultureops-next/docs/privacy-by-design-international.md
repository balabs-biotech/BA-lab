# BA Labs — Privacy, cookies & international data protection baseline

**Status:** engineering requirements / launch gate, not a final legal opinion or a published privacy notice.  
**Applies to:** BA Labs public portal and the GreenTech, Myco and Labo applications, including web, Android, APIs, authentication, telemetry, backups and support workflows.  
**Last reviewed:** 29 December 2026.

## 1. Non-negotiable principles

1. Privacy by design and by default. Collect the minimum data required for a defined feature; do not add analytics, advertising trackers, session replay or third-party pixels by default.
2. Be accurate and transparent. The public notice must describe the actual deployed providers, processing purposes, data categories, recipients, hosting/backup regions, retention periods and user rights. Never claim that data stays in Algeria unless every relevant service and copy actually does.
3. Separate personal data from operational/business data. Cultivation, laboratory and farm records may be commercially confidential even when not personal data. Apply tenant isolation and access control to both.
4. No production launch with unknown data flows, unreviewed subprocessors, undocumented cross-border transfers, or non-essential trackers firing before consent.
5. Design for future regional hosting: provider endpoints, storage regions, backup locations and encryption keys must be configurable; avoid hard-coding a foreign region into the product architecture.
6. Do not use a consent checkbox as a substitute for a valid legal basis, a required regulator authorization, a processor contract or a transfer mechanism.

## 2. Algeria legal baseline — mandatory legal review before live personal-data transfers

The Algerian baseline is Law 18-07 of 10 June 2018, as amended and supplemented by Law 25-11 of 24 July 2025 (Official Journal No. 48, 2025).

- Law 18-07 applies to processing by private persons/legal entities established in Algeria and can also apply to certain processing by non-established controllers using means in Algeria. See Article 4.
- Article 44 of Law 18-07 requires prior authorization from the national authority for transferring personal data to a foreign state and requires an adequate level of protection in that destination. Article 45 lists specific derogations; do not assume that a general acceptance checkbox or a broad clause in the privacy notice automatically makes a routine cloud-hosting arrangement lawful.
- Law 25-11 added (among other things) a personal-data protection officer framework (Articles 41 bis and 41 bis 1), a controller/processor record of processing activities (Article 41 bis 2), and automated processing-operation logs (Article 41 bis 3).
- Before enabling foreign hosting or foreign support/analytics/authentication services for Algerian users, identify the exact data flows and countries, review the current ANPDP procedure and obtain Algerian legal advice on the required authorization/exception and formalities. Do not infer that the 2025 amendment removed Article 44; it did not amend that article in the published amending text.
- Do not state that Algerian law imposes a universal rule that every category of data must physically remain in Algeria. The concrete issue to assess is the statutory regime for transfers of personal data abroad, plus any sector-specific or contractual rules applicable to a particular customer or dataset.

**Launch gate:** no routine transfer of Algerian users' personal data to foreign infrastructure until the Article 44/45 position, ANPDP requirements and the chosen provider arrangement have been reviewed and documented. If this cannot be completed for a service, disable that service for personal data or keep the affected processing local/on-device until resolved. This is a compliance gate, not a claim that a privacy notice alone can cure the issue.

## 3. International baseline

Use a high common baseline, then add country-specific rules when a market is targeted or a law applies.

- GDPR: assess territorial scope (including offering services to or monitoring people in the EEA); document a lawful basis, transparency, data-subject rights, processor contracts and security. For transfers from the EEA to a third country, use an applicable adequacy decision or a valid safeguard such as the European Commission's Standard Contractual Clauses (SCCs), with any required transfer assessment and supplementary measures. Do not assume SCCs solve Algerian transfer authorization requirements.
- EU/EEA and UK cookies/ePrivacy/PECR: obtain prior, freely given, specific, informed and affirmative consent for non-essential cookies and similar tracking technologies where required. Strictly necessary technologies may be exempt only when genuinely necessary for a service the user requested.
- Other markets: maintain a jurisdiction matrix before targeted launch (for example, US state privacy laws, Brazil LGPD, Canada, Switzerland and other markets actually served). Do not describe one policy as automatically satisfying every country's law.

## 4. Cookies and similar technologies

**Default configuration: no non-essential cookies or trackers.**

- Only strictly necessary session, authentication, security, load-balancing and preference technologies may run before consent, and only when genuinely necessary.
- Analytics, advertising, attribution, embedded third-party media, social widgets, session replay, fingerprinting and cross-site tracking must be off until the user gives the required consent. Prefer privacy-preserving, first-party aggregate analytics only after legal review.
- Show a clear consent interface with equally accessible **Accept all**, **Reject non-essential** and **Customize** actions. No preselected optional categories, bundled consent, forced scrolling, deceptive colors or implied consent from continued browsing.
- Give users a persistent way to reopen settings and withdraw consent as easily as they gave it. Withdrawal must stop future optional collection and trigger deletion/expiry of optional identifiers where feasible.
- Record consent version, timestamp, categories and relevant policy version. Do not store more identifying information than needed to demonstrate the choice.
- Publish a live cookie/SDK inventory: identifier/name, provider, purpose, category, first/third party, duration, data collected, recipient and processing/storage country. Keep the inventory synchronized with the deployed code.
- Treat local storage, IndexedDB, pixels, SDK identifiers and device storage as privacy-relevant technologies; calling something “not a cookie” does not make it exempt from applicable rules.
- Do not load optional third-party scripts, fonts, maps, video embeds or analytics before the relevant consent where they set/read identifiers or transmit personal data. Prefer self-hosted assets where practical.
- Native Android: ship no advertising/analytics SDK by default. Review SDK/device identifiers and permission prompts against the rules in each target market.

## 5. Data categories, purposes and minimization

For each feature, maintain a data map with:
- account and authentication data;
- organization membership, roles and access/audit events;
- support/contact information;
- technical/security logs and diagnostics;
- operational records for Myco, Labo and GreenTech;
- optional marketing/newsletter data, kept separate from product accounts.

For every field, document purpose, lawful basis, whether optional, source, recipients, region, retention, deletion/export behavior and access roles. Avoid collecting precise location, biometrics, health data, children's data or other sensitive categories unless a separately approved feature genuinely requires them.

Do not use customer operational records, prompts or uploaded files to train models or for unrelated product analytics without a separately reviewed legal basis and clear opt-in where required. Redact secrets, passwords, access tokens and sensitive record contents from logs.

## 6. Storage, hosting and security controls

- Maintain a provider/subprocessor register covering database, authentication, object storage, backups, email, CDN/WAF, monitoring, error reporting, analytics, AI/model APIs and support tooling. Record legal entity, service, role, data types, primary region, backup/replica regions, support access countries, subprocessors, DPA and deletion terms.
- Select explicit regions; verify the region for primary data, replicas, backups, logs and disaster recovery. Provider headquarters are not evidence of data location.
- Encrypt data in transit (TLS) and at rest. Keep encryption keys and production secrets out of source control, browser bundles and logs. Restrict administrative access with MFA and least privilege.
- Enforce tenant isolation server-side on every read/write. Never rely on a role or organization ID supplied by the browser. Keep authorization checks authoritative on the server.
- Use secure, HttpOnly, SameSite cookies for browser sessions when the architecture supports a server-side session/BFF. For a static SPA that cannot issue HttpOnly cookies, do not pretend JavaScript storage is equivalent; minimize token lifetime/scope, avoid persistent refresh tokens in localStorage/IndexedDB, apply strict CSP and XSS controls, and document the residual risk before release.
- Android secrets/tokens must use platform-protected storage (Android Keystore-backed encryption). Never place secrets in logs or backups.
- IndexedDB is for offline operational records, not a vault for long-lived refresh tokens or plaintext secrets. Minimize cached personal data, scope it to the authenticated tenant, encrypt especially sensitive fields where feasible, define expiry and wipe/logout behavior, and protect against cross-account leakage on shared devices.
- Define retention periods for primary data, logs, backups, exports and support tickets. Delete or irreversibly anonymize data when no longer needed, subject to legal retention duties. Backups must expire on a documented schedule.
- Provide export, correction, deletion/closure and objection/request workflows appropriate to applicable law. Deletion must propagate to processors and queued jobs where technically and legally possible; document exceptions.
- Maintain incident response: detection, containment, evidence preservation, risk assessment, regulator/user notification timelines per applicable law, and a breach register.
- Maintain access/change logs for personal-data operations, protect logs from alteration, limit access and retention, and never log secrets.

## 7. Required public documents and product UX

Before public launch, prepare and publish:
1. Privacy notice (FR/EN/AR initially), naming the actual legal controller and contact details; purposes and legal bases; categories; recipients/processors; actual countries/regions and transfers; retention; rights and request channel; complaints/authority information; children; security overview; policy version/date.
2. Cookie and similar-technologies notice, plus the working preference center and current inventory.
3. Terms of service and acceptable-use rules, separate from the privacy notice.
4. Processor/data-processing agreements and transfer documents for each applicable provider/customer relationship.
5. Internal records of processing, subprocessor register, data-flow map, retention schedule, access matrix, incident plan and consent evidence.

Do not publish placeholders as if they were real facts. The controller's exact registered legal name, address, privacy contact/DPO contact, provider names, processing countries, retention periods and actual technologies must be filled from verified company and deployment information.

## 8. Implementation acceptance checklist

- [ ] Inventory every live cookie, SDK, browser storage mechanism, API, provider and data flow.
- [ ] Confirm actual primary, replica, backup, log and support-access countries for every provider.
- [ ] Obtain Algerian legal review of Article 44/45 and ANPDP authorization/filing requirements before foreign personal-data transfers.
- [ ] Assess GDPR/UK GDPR/ePrivacy and other target-market applicability; prepare SCCs/UK transfer documents where applicable.
- [ ] Remove optional trackers and third-party scripts by default.
- [ ] Implement consent with Accept / Reject / Customize, no pre-consent optional tracking, persistent settings and withdrawal.
- [ ] Test consent behavior in clean browser profiles and verify network requests before/after consent.
- [ ] Implement retention, export, correction, deletion, logout/cache clearing and backup expiry.
- [ ] Verify RLS/tenant boundaries, MFA for administrators, encryption, secrets handling, audit logging and incident response.
- [ ] Publish accurate FR/EN/AR notices only after real data inventory and legal review.
- [ ] Keep an auditable record of review date, owner, decisions and changes.

## 9. References

- Algeria, Law 18-07 (10 June 2018), notably Articles 4, 9, 32, 39, 43–45; official text copy: https://www.aece.dz/static/docs/Loi_n_18-07.pdf
- Algeria, Law 25-11 (24 July 2025), Official Journal No. 48; official publication copy: https://douane.gov.dz/IMG/pdf/loi_18-07_du_24_07_2025_fr_dz.pdf
- European Commission, GDPR Regulation (EU) 2016/679, especially Articles 5, 12–22, 28, 32 and 44–49: https://eur-lex.europa.eu/eli/reg/2016/679/oj/eng/
- European Commission, Standard Contractual Clauses: https://commission.europa.eu/law/law-topic/data-protection/international-dimension-data-protection/standard-contractual-clauses-scc_en
- UK ICO, Cookies and similar technologies: https://ico.org.uk/for-organisations/direct-marketing-and-privacy-and-electronic-communications/guide-to-pecr/cookies-and-similar-technologies/
- EU, Your Europe — online privacy and cookies: https://europa.eu/youreurope/citizens/consumers/internet-telecoms/data-protection-online-privacy/index_en.htm

**Important:** This engineering baseline is not legal advice and does not certify compliance. Obtain review from a qualified Algerian privacy lawyer/consultant and, for each target market, a competent local adviser before production processing or cross-border transfers.
