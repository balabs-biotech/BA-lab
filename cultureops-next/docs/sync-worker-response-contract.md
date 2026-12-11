# CultureOps Next — contrat de traitement des réponses du worker

Ce document prépare la sous-étape 4/5 du worker de synchronisation. Il ne constitue pas une preuve d'implémentation et ne modifie pas les pourcentages officiels.

## Invariant non négociable

Une réponse de transport ne peut jamais acquitter une opération par sa seule présence ou par un statut HTTP favorable. L'outbox ne passe à un état terminal que si le résultat est validé contre l'opération réclamée et si l'écriture locale est commitée sous le lease exact qui a autorisé l'envoi.

Le worker ne doit jamais reconstruire un payload canonique ni recalculer une identité d'opération à partir d'un objet de réponse non fiable.

## Préconditions avant envoi

1. La lecture FIFO a été commitée.
2. Le claim de l'opération FIFO a été commité dans une transaction distincte.
3. Le lease retourné correspond à l'identifiant de l'opération.
4. L'enveloppe est construite à partir des métadonnées versionnées et des octets canoniques épinglés à l'enqueue.
5. L'enveloppe passe `validate_for_dispatch` contre le document de capacités obtenu par l'adaptateur.
6. Le transport reste fourni par la plateforme ; le crate runtime ne dépend d'aucun client HTTP, SDK Android, SDK navigateur ou SDK Supabase.

Une opération legacy sans octets canoniques vérifiés, un protocole non supporté, un schéma absent, une taille excessive ou un digest incorrect ne doit pas être envoyé.

## Résultats et transitions locales

| Résultat du transport | Validation obligatoire | Transition locale |
|---|---|---|
| `Applied(receipt)` | scope, operation_id et payload_digest identiques à la demande ; date d'accusé non négative | `acknowledge_claimed` puis commit |
| `AlreadyApplied(receipt)` | mêmes contrôles stricts que `Applied` ; le reçu idempotent doit être celui de la même opération et du même digest | `acknowledge_claimed` puis commit |
| Conflit métier explicite | identifiant du conflit identique à l'opération réclamée ; scope fourni par le contexte local vérifié ; lease encore valide | `mark_conflict_claimed` puis commit |
| `PayloadMismatch` ou reçu malformé | aucune acceptation implicite | ne pas acquitter ; conserver l'opération pour diagnostic/reprise contrôlée |
| Erreur réseau, délai dépassé ou réponse inconnue | aucune preuve d'application durable | ne pas acquitter ; conserver l'état réclamé jusqu'à expiration/récupération du lease |
| Échec de transaction locale après réponse valide | le serveur peut avoir appliqué l'opération | ne pas simuler un commit ; conserver la possibilité de rejouer avec la même clé idempotente |

## Ordre de persistance

Pour une acceptation validée :
1. ouvrir une transaction locale sur le même `LocalStorageScope` ;
2. appeler `acknowledge_claimed` avec le lease exact et l'horodatage du reçu ;
3. commit ;
4. ne déclarer la livraison terminée qu'après le succès du commit.

Pour un conflit métier validé :
1. ouvrir une transaction locale sur le même scope ;
2. appeler `mark_conflict_claimed` avec le conflit et le lease exact ;
3. commit ;
4. ne déclarer le conflit enregistré qu'après le succès du commit.

Si le lease a expiré ou a été remplacé pendant l'appel réseau, l'adaptateur doit refuser la mutation. Une réponse tardive ne doit jamais écraser le propriétaire courant.

## Matrice TDD minimale

Les tests doivent être écrits avant l'implémentation de l'orchestrateur de réponse.

- Un reçu exact `Applied` est acquitté après commit.
- Un reçu exact `AlreadyApplied` est traité comme une réussite idempotente.
- Un reçu d'un autre scope n'acquitte rien.
- Un reçu d'un autre operation_id n'acquitte rien.
- Un reçu avec un digest différent n'acquitte rien.
- Un reçu avec un horodatage négatif n'acquitte rien.
- Un conflit portant un autre operation_id n'est pas enregistré.
- Une erreur de transport ne déclenche aucune mutation terminale.
- Un échec de commit local ne produit pas un résultat runtime « terminé ».
- Un lease expiré ou remplacé ne permet aucune mutation.
- Les opérations suivantes restent bloquées tant que la tête FIFO n'a pas reçu un résultat terminal durable.

## Frontière d'architecture

Le runtime orchestre les décisions et les transactions. Les adaptateurs fournissent :
- le document de capacités authentifié et sa stratégie de cache ;
- la construction de l'enveloppe depuis le contexte de session vérifié ;
- le transport et le décodage strict de la réponse ;
- le stockage local et l'horloge.

Le serveur reste responsable de l'authentification, de l'autorisation, de l'isolation du tenant, de l'idempotence atomique et de l'émission du reçu durable. Un document de capacités ne vaut jamais autorisation.

## Statut

- Contrats Core disponibles : `SyncTransportEnvelope`, `SyncCapabilityDocument`, `SyncApplyOutcome`, `SyncApplyReceipt`, `OfflineSyncQueuePort::acknowledge_claimed` et `mark_conflict_claimed`.
- Sous-étape 4/5 : **partiellement implémentée**. `validate_sync_apply_outcome` vérifie le scope, l'identifiant, le digest et l'horodatage ; `persist_sync_apply_outcome` persiste l'acquittement avec le lease exact et ne retourne une réussite qu'après commit. Tests de validation et de persistance ajoutés. Le transport de plateforme, le décodage strict de la réponse distante et l'orchestration d'envoi restent à intégrer.
- Sous-étape 5/5 : **non implémentée**.
- CI `CultureOps Rust Core` réussie sur le commit `066f0bfbba5b8e30b3dd5304e0d068ba3315faeb` : formatage, frontières, tests métier et Clippy. La validation de ce sous-ensemble ne termine pas la sous-étape 4/5 et ne modifie pas le 60 % interne.


## Mise à jour de validation — 11 décembre 2026

La récupération d'un acquittement dont la confirmation de commit local est ambiguë est maintenant intégrée à `run_one_sync_worker_invocation` et validée sur SQLite réel. Après l'erreur au commit d'acquittement, le runtime ouvre une transaction de lecture fraîche : une phase durable `Acknowledged` donne `RecoveredAcknowledgement` sans nouvel appel réseau ; `Pending`, `Conflicted` ou une ligne absente ne sont jamais promues en succès.

Preuves CI sur le commit `d928e0cf113c77580fa1aaf227eeac4af4d67caa` :

- `worker_recovers_only_durable_acknowledgement_after_commit_error_without_resending` — matrice de phases durables dans le runtime.
- `one_shot_dispatch_recovers_acknowledgement_after_sqlite_commit_confirmation_is_lost` — parcours complet worker/SQLite, relecture durable et absence de second envoi.
- Workflows `CultureOps Rust Core` et `CI` : succès.

La sous-étape de récupération du worker est couverte au niveau de l'orchestration Rust. Le transport concret, le décodage strict d'une réponse HTTP, le contrat serveur idempotent transactionnel et les ordonnanceurs de plateforme restent hors périmètre de cette validation. Aucun endpoint ou format réseau ne peut être considéré comme adopté à ce stade.
