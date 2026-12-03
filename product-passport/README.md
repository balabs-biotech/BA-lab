# Passeport produit — page publique

Cette page est la surface publique de consultation du Passeport produit BA Labs. Elle reste dans le dépôt principal `BA-lab`, dans son propre répertoire.

## Accès

- Page publique : https://ba-labs-product-passport.pages.dev/
- Format QR compatible avec l'administration existante : `https://ba-labs-product-passport.pages.dev/#/p?token=<jeton>`
- Format direct également accepté : `https://ba-labs-product-passport.pages.dev/?token=<jeton>`

Le jeton est opaque, généré côté serveur et transmis une seule fois lors de la création ou de la rotation du QR. La base conserve son empreinte SHA-256, jamais le jeton en clair. Si le jeton d'un passeport en brouillon est perdu avant publication, l'administration peut régénérer le QR : l'ancien jeton est remplacé et ne peut plus être utilisé. Pour un passeport publié, la révocation reste obligatoire avant toute rotation.

## Contrat de données

La page appelle uniquement la fonction Edge `public-passport`. Elle ne lit aucune table de production directement. La fonction ne renvoie que le snapshot immuable de la version publiée.

Champs du snapshot consommés :
- `passport_code`, `schema_version`, `published_at`, `status`
- `product.name`, `product.code`, `product.category`, `product.description`, `product.usage`
- `lot.code`, `lot.manufactured_on`, `lot.expires_on`
- `quality.status`, `quality.reviewed_passing_checks`
- `alerts[]` : `title`, `summary`, `published_at`
- La publication d'une alerte liée à un lot, un produit ou une famille crée automatiquement une nouvelle version des passeports déjà publiés concernés, sans rotation du jeton QR.

## Sécurité

- La page QR publique n'embarque aucune clé Supabase : elle transmet uniquement le jeton opaque à la fonction `public-passport`, qui le vérifie côté serveur.
- L'administration utilise une clé Supabase publique `publishable` pour établir la session Auth ; cette clé n'accorde pas de privilèges `service_role`.
- La clé `service_role` reste exclusivement côté Edge Function ; les opérations sensibles passent par `passport-admin` et les contrôles de rôle côté serveur.
- Les données dynamiques sont injectées avec `textContent`, pas avec du HTML interprété.
- Les réponses du passeport sont demandées avec `Cache-Control: no-store`.
- La page est servie avec CSP, `X-Content-Type-Options`, `Referrer-Policy` et protection contre l'intégration en iframe.

## Mode de fonctionnement

La vérification publique par QR est volontairement **online-first** :
- chaque scan interroge la fonction Edge `public-passport` pour vérifier l'état publié actuel ;
- aucune copie locale, file IndexedDB, synchronisation hors ligne ou service worker n'est utilisé ;
- si la connexion est indisponible, la page indique que la vérification ne peut pas être effectuée et demande de réessayer ;
- l'administration reste un outil interne authentifié, distinct de la page publique.

Le Passeport Produit sert à vérifier une version publiée et doit éviter de présenter une information locale potentiellement périmée comme une vérification actuelle.

## Vérification

Tests locaux et CI :
```sh
node --check product-passport/passport.js
node --test product-passport/tests/passport-contract.test.mjs
```

Le déploiement Cloudflare Pages actuel est un Direct Upload. Le dépôt GitHub reste la source de vérité. La connexion Git Cloudflare doit être réparée avant d'automatiser les prochains déploiements depuis les commits.


## Administration

L'interface d'administration React/Vite est maintenue dans `product-passport/admin/`. Le mode structure `/admin/?workspace=empty` affiche la véritable interface avec des listes vides, sans connexion ni appel Supabase ; les écritures y sont neutralisées. Le mode normal exige une session Supabase Auth et le contrôle des rôles côté serveur par `passport-admin`. Les instructions de compilation et de déploiement sont dans `product-passport/admin/README.md`.


## Backend versionné

Les sources des fonctions Edge utilisées par le passeport sont également conservées dans ce dépôt :
- `supabase/functions/passport-admin/index.ts` — console privée, JWT obligatoire et contrôle du rôle applicatif côté serveur.
- `supabase/functions/public-passport/index.ts` — lecture publique par jeton opaque, limitée au snapshot publié.
- `supabase/config.toml` — paramètres JWT explicites : vérification activée pour l'administration et désactivée pour l'endpoint QR public, qui réalise sa propre validation par jeton.

Ces fichiers ont été récupérés depuis les versions actives du projet Supabase BA Labs. Les tests de contrat correspondants sont dans `supabase/tests/product-passport-functions.test.mjs`. Toute modification future doit être testée puis déployée sur le projet Supabase actif ; le simple déploiement Cloudflare ne met pas à jour les fonctions Edge.


## Liaison avec la traçabilité biologique CultureOps

Un lot de produit peut être relié à un lot de production CultureOps déjà libéré. Le serveur vérifie l'appartenance de l'opérateur à l'organisation source. La divulgation de la traçabilité biologique sur le QR est facultative et désactivée par défaut. Lorsqu'elle est activée explicitement, l'instantané public ne peut exposer que l'organisme, la désignation de la souche, la génération lorsqu'elle est renseignée, le format de culture, le type du lot source et sa date de production. Les recettes, protocoles, notes internes, identifiants d'organisation et identifiants des enregistrements source restent privés.
