# ADR 001 — Stockage local-first, Supabase et Notion

- Statut : accepté comme direction d'architecture
- Date : 2026-12-02
- Périmètre : Culture Ops Next
- Décision structurante : Culture Ops reste utilisable localement, Supabase est la référence opérationnelle synchronisée et Notion est une destination documentaire facultative.

## 1. Objectifs

1. Permettre de travailler lorsque le réseau est absent ou instable.
2. Ne pas perdre les observations et opérations saisies sur un appareil.
3. Retrouver les données après changement ou perte de téléphone.
4. Permettre plusieurs appareils et plusieurs membres d'une organisation.
5. Donner une représentation lisible des activités dans Notion sans rendre Notion indispensable.
6. Garder les formats de données exportables et indépendants d'un fournisseur.

## 2. Responsabilité des trois stockages

### Stockage local — espace de travail immédiat

- Web/PWA : IndexedDB pour les enregistrements structurés et la file de synchronisation.
- Application mobile native ultérieure : SQLite derrière le même port applicatif.
- Conserve le cache de lecture, les opérations créées localement, les pièces jointes en attente et l'état de synchronisation.
- Les données locales sont associées au compte et à l'organisation active ; elles ne doivent jamais être affichées à un autre compte sur le même appareil.
- La suppression de données locales ne doit pas être confondue avec la suppression des données centrales.

### Supabase — référence opérationnelle

- PostgreSQL reste la référence partagée pour les données opérationnelles.
- Auth, organisations, RLS et Edge Functions restent les frontières d'identité et d'autorisation.
- Les opérations synchronisées sont contrôlées côté serveur ; le client ne peut jamais s'auto-attribuer une organisation ou un acteur.
- Les identifiants d'opération sont stables et uniques. Le serveur doit rendre les reprises idempotentes.
- Les sauvegardes/restaurations PostgreSQL et les exports indépendants constituent les voies de récupération centrale.

### Notion — mémoire documentaire facultative

Notion reçoit des vues documentaires sélectionnées, pas le journal transactionnel complet.

Exemples :
- un carnet par exploitation ou espace de travail ;
- une page de suivi par cycle ou lot important ;
- synthèses d'observations et de contrôles ;
- bilans périodiques de production ;
- rapports de rendement et comptes rendus exportables.

Notion n'est pas utilisé pour :
- authentifier un utilisateur ou déterminer ses droits ;
- prendre des décisions de sécurité ;
- piloter les opérations en temps réel ;
- remplacer les relations et contraintes de PostgreSQL ;
- constituer l'unique copie d'un historique opérationnel.

L'utilisateur doit pouvoir utiliser Culture Ops sans compte Notion ou après révocation de l'intégration.

## 3. Flux d'une opération

1. Le client construit une enveloppe d'opération versionnée avec un UUID stable.
2. L'opération est écrite dans le stockage local et la file d'attente locale dans une transaction.
3. L'interface confirme l'enregistrement local, en affichant clairement que la synchronisation reste en attente si le réseau est indisponible.
4. Le synchroniseur envoie les opérations en attente à une frontière serveur authentifiée.
5. Le serveur vérifie l'identité, l'appartenance à l'organisation, les règles métier et la clé d'idempotence.
6. Après confirmation serveur, le client marque l'opération synchronisée et actualise son cache.
7. Si Notion est activé, une tâche documentaire distincte produit ou actualise les pages et synthèses prévues.

Une erreur Notion ne doit jamais annuler une opération déjà enregistrée dans Supabase. Une indisponibilité Supabase ne doit pas effacer une opération locale en attente.

## 4. Règles de synchronisation

- UUID d'opération généré une seule fois à la création ; jamais renouvelé lors d'une reprise.
- Idempotence côté serveur obligatoire avant d'activer les écritures hors ligne.
- File persistante avec états explicites : pending, syncing, synced, retryable_error, permanent_error.
- Backoff progressif et reprise au retour du réseau.
- Ne jamais considérer une réponse réseau ambiguë comme un échec certain : reprendre avec le même identifiant.
- Détecter les conflits métier ; ne pas appliquer une règle « dernier écrit gagnant » aveugle aux lots, mesures ou opérations biologiques.
- Conserver la provenance : auteur, organisation, appareil, date de création locale et date de réception serveur.
- Versionner les schémas d'opération et prévoir des migrations de payload.
- Les données synchronisées ne sont pas supprimées du stockage local avant confirmation et politique de rétention explicite.

## 5. Récupération et portabilité

- Nouvel appareil : authentification Supabase, résolution du contexte d'organisation, puis rechargement des données autorisées.
- Appareil hors ligne : consultation des données locales déjà mises en cache ; les données non téléchargées restent indisponibles jusqu'à synchronisation.
- Export utilisateur : JSON structuré comme format de sauvegarde fidèle ; CSV pour les tableaux ; PDF pour les rapports lisibles.
- Import : validation de schéma, aperçu, détection des doublons par identifiant, confirmation avant écriture.
- Notion : consultation des synthèses documentaires ; ne pas présenter Notion comme mécanisme de restauration de la base.
- Les sauvegardes centrales doivent être testées par des exercices de restauration, pas seulement supposées disponibles.

## 6. Sécurité et confidentialité

- Aucun secret Supabase privilégié dans le navigateur ou le stockage local.
- Les clés locales ne sont pas une preuve d'autorisation ; RLS et les fonctions serveur restent la frontière.
- Les données locales sont isolées par utilisateur/organisation et nettoyées lors de la déconnexion selon la politique retenue.
- La connexion Notion est explicitement autorisée par l'utilisateur et limitée à l'espace et aux pages nécessaires.
- Ne pas copier par défaut toutes les observations, données personnelles ou pièces jointes dans Notion.
- La révocation de Notion arrête les futures synchronisations documentaires sans bloquer Culture Ops.

## 7. Architecture logicielle

- Le domaine et les cas d'usage dépendent de ports, pas directement d'IndexedDB, SQLite, Supabase ou Notion.
- Adaptateurs prévus : IndexedDB, SQLite, Supabase, Notion.
- Le journal local et l'outbox sont des composants applicatifs explicites, testables indépendamment.
- Les contrats d'opération sont versionnés et validés avant stockage ou synchronisation.
- Rust n'est introduit que si un noyau commun mobile/WebAssembly, des calculs lourds ou des exigences de performance mesurées le justifient. Les frontières de stockage restent indépendantes du langage.

## 8. Ordre de réalisation

1. Contrats de données et enveloppes d'opérations versionnées.
2. Ports de stockage local et d'outbox.
3. Adaptateur IndexedDB avec tests de persistance, reprise et isolation.
4. Cache local de lecture pour les premiers modules.
5. Endpoint serveur idempotent et synchronisation en lecture/écriture contrôlée.
6. Gestion des conflits et tests de reprise réseau.
7. Exports/imports JSON, CSV et PDF.
8. Connecteur Notion facultatif pour carnets et synthèses, avec file documentaire séparée.
9. Adaptateur SQLite lorsque l'application mobile native est engagée.

## 9. Hors périmètre immédiat

- Aucun changement de schéma Supabase de production dans cette étape.
- Aucun stockage du journal complet dans Notion.
- Aucune synchronisation automatique vers un espace Notion sans consentement explicite.
- Aucune activation d'écritures hors ligne avant validation des contrôles d'idempotence, d'autorisation et de conflits.
