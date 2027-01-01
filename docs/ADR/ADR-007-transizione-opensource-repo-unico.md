# ADR-007: Transizione Open Source, Licenza GPL-3.0-only e Consolidamento in Repository Unico

- **Stato:** Approvato / Implementato
- **Data:** 2027-01-01
- **Autore:** `money-architect`
- **Dipende da:** `ADR-001`, `ADR-002`, `ADR-005`, `ADR-006`
- **Versione target:** `v0.3.0`

---

## 1. Contesto e Problema

Fino alla release `v0.2.3`, Renar ha adottato un modello dual-repo:
- repository sorgente privato per codice, workflow di build e gestione del progetto;
- repository pubblico separato `pierok7/renar-releases` dedicato alla distribuzione di installer firmati Ed25519 e `latest.json` per l'auto-updater.

Con il passaggio di Renar a progetto Open Source (a partire da `v0.3.0`), questo modello presenta tre criticità:
1. **Assenza di trasparenza verificabile:** gli utenti non possono ispezionare e compilare il codice sorgente che protegge i propri dati finanziari.
2. **Duplicazione operativa:** mantenere separati sorgenti e release richiede un PAT aggiuntivo (`RELEASE_REPO_TOKEN`) anche per il flusso standard di rilascio e complica contribution, issue tracking e audit comunitari.
3. **Igiene repository e sicurezza CI/CD:** la pubblicazione dei sorgenti richiede l'esclusione dei file di governance locale, una storia Git pulita da zero, una licenza copyleft chiara e un workflow CI privo di secrets per validare le Pull Request esterne.

---

## 2. Opzioni Valutate e Alternative Scartate

| Opzione | Descrizione | Esito | Motivazione |
| :--- | :--- | :--- | :--- |
| **Opzione A (scelta)** | Repository unico pubblico `pierok7/renar` (sorgenti + release + `latest.json`) con release ponte `v0.3.0` mirrorata su `pierok7/renar-releases` | **Scelta** | Massima semplicità e trasparenza Open Source; migrazione trasparente dei client `v0.2.x` verso il nuovo endpoint |
| **Opzione B** | Mantenere dual-repo (`renar` sorgente + `renar-releases` binari) | Scartata | Riduce la leggibilità per gli utenti, mantiene dipendenza permanente da PAT cross-repo |
| **Licenza MIT / Apache-2.0** | Licenza permissiva | Scartata | `GPL-3.0-only` garantisce che eventuali fork e distribuzioni derivate restino open source e ispezionabili |

---

## 3. Decisione Architetturale Dettagliata

### 3.1 Licenza
- Adozione della licenza **GNU General Public License v3.0 only (`GPL-3.0-only`)**.
- File `LICENSE` ufficiale integrale alla root del repository (testo FSF, 29 June 2007).
- Campo `"license": "GPL-3.0-only"` e `"repository"` in `package.json`.

### 3.2 Consolidamento Repository Unico (`pierok7/renar`) e Migrazione Updater
1. **Nuovo endpoint updater** in `src-tauri/tauri.conf.json`:
   ```json
   "endpoints": [
     "https://github.com/pierok7/renar/releases/latest/download/latest.json"
   ]
   ```
2. **Chiave pubblica Ed25519 invariata:** la `pubkey` Minisign configurata in `src-tauri/tauri.conf.json` non cambia, preservando la catena di fiducia per tutti i client esistenti (`v0.2.x` → `v0.3.0+`).
3. **Release ponte `v0.3.0`:** il workflow `.github/workflows/build.yml` pubblica nativamente release, installer e `latest.json` su `pierok7/renar` tramite `GITHUB_TOKEN`, ed esegue un job `bridge-mirror` che replica asset e `latest.json` su `pierok7/renar-releases` (se `RELEASE_REPO_TOKEN` è configurato). I client `v0.2.x` ricevono così `v0.3.0`, che al riavvio punta definitivamente a `pierok7/renar`.

### 3.3 Igiene Open Source e Storia Git
- Esclusione dal repository pubblico dei file di governance locale e di ambiente agente tramite `.gitignore`:
  - `.agents/`
  - `project.config.json`
  - `STATE.md`
- Storia Git pubblica inizializzata in modo pulito (zero dati reali, zero percorsi locali utente, zero riferimenti a infrastruttura interna, zero chiavi private).
- Documentazione pubblica completa nella root:
  - `README.md` (inglese, lingua principale del progetto)
  - `README.it.md` (italiano)
  - `SECURITY.md` (disclosure, perimetro offline, verifica firma Ed25519, threat model)
  - `CONTRIBUTING.md` (processo PR, test locali, workflow ADR, policy privacy)

### 3.4 Separazione Workflow CI e Release
- **`.github/workflows/ci.yml`:** attivato su `push` a `main` e `pull_request`, con `permissions: contents: read` e **zero secrets**. Tutte le GitHub Actions sono pinnate a commit SHA-40 immutabile. Esegue:
  - `npm ci`, `npm audit --omit=dev`, `npx tsc --noEmit`, `npx vitest run`, `npm run build`
  - `cargo audit --file src-tauri/Cargo.lock`, `cargo test --manifest-path src-tauri/Cargo.toml --workspace`
- **`.github/workflows/build.yml`:** attivato solo su tag `v*` o `workflow_dispatch`. Build & sign Windows/macOS Universal con `TAURI_SIGNING_PRIVATE_KEY` e pubblicazione su `pierok7/renar` (`permissions: contents: write`), seguita dal job `bridge-mirror` opzionale verso `pierok7/renar-releases` (usando `gh` CLI preinstallata su `ubuntu-latest`, senza action di terze parti aggiuntive).

---

## 4. Impatti su Sicurezza, Dati, Cifratura e Packaging

- **Sicurezza & Rete:** il perimetro `offline_local` resta rigorosamente invariato (`connect-src 'none'`). Nessuna telemetria o servizio cloud viene introdotto.
- **Cifratura & Vault:** nessuna modifica al formato `MNYV1` o ai parametri Argon2id / AES-256-GCM.
- **Supply Chain:** tutte le action CI/CD restano pinnate a SHA-40; le PR esterne girano in sandbox `contents: read` senza accesso a secrets.
- **Compatibilità aggiornamenti:** i client `v0.2.x` si aggiornano a `v0.3.0` tramite il mirror ponte e successivamente si allineano automaticamente a `pierok7/renar`.

---

## 5. File Coinvolti

- `LICENSE`
- `package.json`, `package-lock.json`, `src-tauri/tauri.conf.json`
- `.gitignore`
- `.github/workflows/ci.yml`, `.github/workflows/build.yml`
- `README.md`, `README.it.md`, `SECURITY.md`, `CONTRIBUTING.md`
- `docs/ADR/ADR-006-modularizzazione-core-frontend-e-ottimizzazione-asset.md`
- `docs/ADR/ADR-007-transizione-opensource-repo-unico.md`

---

## 6. Criteri di Verifica Deterministici

1. `package.json`, `package-lock.json` e `src-tauri/tauri.conf.json` riportano versione `0.3.0`; `package.json` dichiara `"license": "GPL-3.0-only"`.
2. `LICENSE` contiene il testo integrale ufficiale GNU General Public License v3 (`29 June 2007`).
3. `src-tauri/tauri.conf.json` punta a `https://github.com/pierok7/renar/releases/latest/download/latest.json` mantenendo invariata la `pubkey` Ed25519.
4. `.github/workflows/ci.yml` non referenzia alcun `secrets.*`, usa `permissions: contents: read` e pinna tutte le action a SHA-40.
5. Nessun file pubblico contiene percorsi locali utente, riferimenti a host interni, chiavi private o dati finanziari reali.
