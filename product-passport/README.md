# Passeport produit — page publique

Cette page est la surface publique de consultation du Passeport produit BA Labs. Elle reste dans le dépôt principal `BA-lab`, dans son propre répertoire.

## Accès

- Page publique : https://ba-labs-product-passport.pages.dev/
- Format QR compatible avec l'administration existante : `https://ba-labs-product-passport.pages.dev/#/p?token=<jeton>`
- Format direct également accepté : `https://ba-labs-product-passport.pages.dev/?token=<jeton>`

Le jeton est opaque, généré côté serveur et transmis une seule fois lors de la création ou de la rotation du QR. La base conserve son empreinte SHA-256, jamais le jeton en clair.

## Contrat de données

La page appelle uniquement la fonction Edge `public-passport`. Elle ne lit aucune table de production directement. La fonction ne renvoie que le snapshot immuable de la version publiée.

Champs du snapshot consommés :
- `passport_code`, `schema_version`, `published_at`, `status`
- `product.name`, `product.code`, `product.category`, `product.description`, `product.usage`
- `lot.code`, `lot.manufactured_on`, `lot.expires_on`
- `quality.status`, `quality.reviewed_passing_checks`
- `alerts[]` : `title`, `summary`, `published_at`

## Sécurité

- Aucune clé Supabase n'est nécessaire dans le navigateur : la fonction publique vérifie le jeton opaque côté serveur.
- La clé `service_role` reste exclusivement côté Edge Function ; aucun accès direct aux tables privées.
- Les données dynamiques sont injectées avec `textContent`, pas avec du HTML interprété.
- Les réponses du passeport sont demandées avec `Cache-Control: no-store`.
- La page est servie avec CSP, `X-Content-Type-Options`, `Referrer-Policy` et protection contre l'intégration en iframe.

## Mode de fonctionnement

La vérification publique par QR est volontairement **online-first** :
- chaque scan interroge la fonction Edge `public-passport` pour vérifier l'état publié actuel ;
- aucune copie locale, file IndexedDB, synchronisation hors ligne ou service worker n'est utilisé ;
- si la connexion est indisponible, la page indique que la vérification ne peut pas être effectuée et demande de réessayer ;
- l'administration reste un outil interne authentifié, distinct de la page publique.

La résilience hors ligne appartient à CultureOps, qui sert à saisir et suivre le travail scientifique. Le Passeport Produit sert à vérifier une version publiée et doit éviter de présenter une information locale potentiellement périmée comme une vérification actuelle.

## Vérification

Tests locaux et CI :
```sh
node --check product-passport/passport.js
node --test product-passport/tests/passport-contract.test.mjs
```

Le déploiement Cloudflare Pages actuel est un Direct Upload. Le dépôt GitHub reste la source de vérité. La connexion Git Cloudflare doit être réparée avant d'automatiser les prochains déploiements depuis les commits.


## Administration

The migrated React/Vite administration source is maintained in `product-passport/admin/`. Its open `#/demo` route is limited to fictitious read-only data. The production administration requires Supabase Auth and the server-side `passport-admin` role check. See `product-passport/admin/README.md` for build and deployment notes.


## Backend versionné

Les sources des fonctions Edge utilisées par le passeport sont également conservées dans ce dépôt :
- `supabase/functions/passport-admin/index.ts` — console privée, JWT obligatoire et contrôle du rôle applicatif côté serveur.
- `supabase/functions/public-passport/index.ts` — lecture publique par jeton opaque, limitée au snapshot publié.
- `supabase/config.toml` — paramètres JWT explicites : vérification activée pour l'administration et désactivée pour l'endpoint QR public, qui réalise sa propre validation par jeton.

Ces fichiers ont été récupérés depuis les versions actives du projet Supabase BA Labs. Les tests de contrat correspondants sont dans `supabase/tests/product-passport-functions.test.mjs`. Toute modification future doit être testée puis déployée sur le projet Supabase actif ; le simple déploiement Cloudflare ne met pas à jour les fonctions Edge.


## CultureOps biological traceability

A product lot can be linked to a released CultureOps production batch. The link is tenant-validated against the current operator's organization membership. Public biological traceability is opt-in per lot and defaults to off. When explicitly enabled, the immutable passport snapshot may expose only the approved organism, strain designation, generation (when recorded), culture format, source batch type and production date. Recipes, protocols, internal notes, organization identifiers and source record IDs remain private.
