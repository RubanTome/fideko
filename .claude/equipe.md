# Équipe d'agents — mode d'emploi du chef de projet

Lu par le chef seulement, quand il lance ou encadre l'équipe. Les sous-agents ne
le lisent pas.

## Rôles et modèles

| Agent      | Modèle | Reçoit                                     | Rend                          |
| ---------- | ------ | ------------------------------------------ | ----------------------------- |
| chef       | Opus   | La demande de l'utilisateur                | Plan + contrat, verdict       |
| `backend`  | Opus   | Contrat + fichiers concernés + contraintes | Code Rust + contrat rempli    |
| `frontend` | Opus   | Contrat + spécification UI                 | Code React + traductions      |
| `testeur`  | Sonnet | Zones modifiées + critères d'acceptation   | Verdict + bugs reproductibles |
| `git`      | Haiku  | Branche, fichiers à commiter, message      | Hash, état du push / de la PR |

Un sous-agent ne peut pas en lancer d'autres : le chef les lance tous.

## Où vivent les fichiers

- Racine du dépôt = QG, toujours sur `equipe-agents`. `.claude/agents/` et ce
  fichier n'existent que sur cette branche, jamais fusionnée dans `main`.
- Une fonctionnalité = une branche = un worktree `wt/<branche>/` (exclu de Git).
- `.claude/team/` (local, exclu de Git) : `memoire/<agent>.md`,
  `<branche>/contrat.md`, `outils/`.
- Cache Rust partagé : `CARGO_TARGET_DIR=%LOCALAPPDATA%\wealthfolio-target`.

## Déroulé

1. **Cadrage (chef)** : reformule, pose seulement les questions qui changent le
   périmètre, puis écrit `.claude/team/<branche>/contrat.md` : Objectif,
   **Critères d'acceptation** (vérifiables, 3 à 8 lignes), Commandes, Types,
   Codes d'erreur, Comportement, Questions, Changements, **Architecture
   impact**. L'utilisateur valide.
2. **Branche (`git`)** : crée la branche et son worktree depuis `main`.
3. **`backend`** puis **`frontend`** (l'un après l'autre par défaut ; en
   parallèle seulement si le contrat est stable et les fichiers disjoints).
4. **Revue du chef** (voir les règles ci-dessous), corrections renvoyées à
   l'agent concerné.
5. **`testeur`** : vérifications larges et parcours dans le navigateur.
6. **`git`** : commit, puis push et PR **seulement** avec l'accord explicite de
   l'utilisateur. L'utilisateur fusionne lui-même.
7. **Carnet** : le chef met `.claude/team/memoire/chef.md` à jour (quelques
   lignes), puis propose de continuer dans une **nouvelle session**.

## Règles d'économie de tokens

**Le chef**

- Une session par fonctionnalité. Le carnet et le contrat font la continuité ;
  ne jamais relire l'historique pour se rappeler où on en est.
- Brief d'agent court (environ 15 lignes) : worktree, chemin du contrat, ce qui
  change par rapport au contrat, critère de fin. Le reste est dans la fiche, la
  mémoire et le contrat de l'agent : ne pas le répéter.
- Revue = **conformité à la demande**, pas relecture ligne à ligne :
  `git diff --stat`, puis seulement le diff des fichiers qui portent la logique
  (service, commande, page). Ne pas lire les traductions, les tests, le
  formatage ni les fichiers générés. Ne pas relancer une vérification qu'un
  agent a déjà lancée, sauf doute précis.
- Pas de revue du travail de `testeur` ni de `git` : le chef lit seulement leur
  verdict (testeur) ou leur hash (git).
- Ne pas envoyer le diff du back-end au front-end, ni l'historique d'un agent à
  un autre : le contrat est le seul lien entre eux.
- Pour une correction, relancer l'agent qui a écrit le code (SendMessage) : il a
  déjà le contexte. Pour un nouveau sujet, un agent neuf coûte moins cher.
- Une petite tâche (question, correction d'une ligne, doc) se fait sans
  l'équipe.

**Tous les agents** (rappelé dans leur fiche)

- Filtrer les sorties de commande (`tail`, `grep`, `Select-Object -Last`) ; ne
  jamais afficher un gros fichier, un `Cargo.lock`, un JSON de traduction entier
  ni un log complet.
- Lire les fichiers par morceaux ciblés, pas en entier.
- Rapport de 15 lignes maximum, format fixe.
- Mémoire de 80 lignes maximum, mise à jour seulement avec ce qui fera gagner du
  temps la prochaine fois.

**Répartition des vérifications** (pas de doublon)

- `backend` / `frontend` : vérifications ciblées sur ce qu'ils ont touché (tests
  du module, `fmt`, Clippy ou lint et type-check du paquet touché).
- `testeur` : vérifications larges une seule fois (compilation des deux
  runtimes, Clippy sur les paquets d'application, tests de parité, i18n,
  navigateur).

## Plus tard

Conteneur Docker de recette sur le serveur de l'utilisateur, accessible au
`testeur`. Pas encore configuré.
