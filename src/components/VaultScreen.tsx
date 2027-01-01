import { FormEvent, useState } from "react";
import {
  AlertCircle,
  Eye,
  FolderOpen,
  KeyRound,
  PlusCircle,
  RotateCcw,
  ShieldCheck,
} from "lucide-react";
import { moneyApi, VaultStatus } from "../types/money";
import { APP_VERSION } from "../utils/appVersion";
import { enableBrowserPreview, isTauriRuntime } from "../utils/browserPreview";
import { extractErrorMessage } from "../utils/format";
import renarLogoLight from "../assets/renar-logo-light.png";
import aqprojectLogoLight from "../assets/aqproject-logo-light.png";

interface VaultScreenProps {
  onUnlocked: (status: VaultStatus) => void;
}

type VaultTab = "unlock" | "create" | "restore";

export function VaultScreen({ onUnlocked }: VaultScreenProps) {
  const [tab, setTab] = useState<VaultTab>("unlock");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // Unlock state
  const [unlockPath, setUnlockPath] = useState("");
  const [unlockPassword, setUnlockPassword] = useState("");

  // Create state
  const [createPath, setCreatePath] = useState("");
  const [createPassword, setCreatePassword] = useState("");
  const [createConfirm, setCreateConfirm] = useState("");

  // Restore state
  const [backupPath, setBackupPath] = useState("");
  const [backupPassword, setBackupPassword] = useState("");
  const [restoreTargetPath, setRestoreTargetPath] = useState("");

  const switchTab = (next: VaultTab) => {
    setTab(next);
    setError(null);
  };

  const handlePickOpenVault = async () => {
    try {
      const picked = await moneyApi.pickVaultFile("open");
      if (picked) setUnlockPath(picked);
    } catch (err) {
      setError(extractErrorMessage(err));
    }
  };

  const handlePickCreateVault = async (forRestore = false) => {
    try {
      const picked = await moneyApi.pickVaultFile("create");
      if (picked) {
        if (forRestore) setRestoreTargetPath(picked);
        else setCreatePath(picked);
      }
    } catch (err) {
      setError(extractErrorMessage(err));
    }
  };

  const handlePickBackup = async () => {
    try {
      const picked = await moneyApi.pickBackupFile("open");
      if (picked) setBackupPath(picked);
    } catch (err) {
      setError(extractErrorMessage(err));
    }
  };

  const handleUnlock = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    if (!unlockPath.trim()) {
      setError("Seleziona un file vault (.renarvault o .moneyvault).");
      return;
    }
    if (!unlockPassword) {
      setError("Inserisci la master password.");
      return;
    }
    setBusy(true);
    try {
      const status = await moneyApi.unlockVault(unlockPath.trim(), unlockPassword);
      onUnlocked(status);
    } catch (err) {
      setError(extractErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleCreate = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    if (!createPath.trim()) {
      setError("Scegli il percorso e il nome del nuovo vault.");
      return;
    }
    if (createPassword.length < 8) {
      setError("La password deve contenere almeno 8 caratteri.");
      return;
    }
    if (createPassword !== createConfirm) {
      setError("Le due password non coincidono.");
      return;
    }
    setBusy(true);
    try {
      const status = await moneyApi.createVault(createPath.trim(), createPassword);
      onUnlocked(status);
    } catch (err) {
      setError(extractErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleRestore = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    if (!backupPath.trim()) {
      setError("Seleziona un file di backup (.renarbak o .moneybak).");
      return;
    }
    if (!backupPassword) {
      setError("Inserisci la password del backup.");
      return;
    }
    setBusy(true);
    try {
      const status = await moneyApi.restoreBackup(
        backupPath.trim(),
        backupPassword,
        restoreTargetPath.trim() ? restoreTargetPath.trim() : null
      );
      onUnlocked(status);
    } catch (err) {
      setError(extractErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="vault-screen">
      <div className="vault-card">
        <div className="vault-card-header">
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, marginBottom: 6 }}>
            <div>
              <img
                src={renarLogoLight}
                alt="Renar"
                style={{ height: 38, width: "auto", display: "block", marginBottom: 4 }}
              />
              <p className="text-secondary" style={{ fontSize: 12 }}>
                Contabilità personale 100% offline con cifratura locale AES-256
              </p>
            </div>
          </div>
          <div className="tabs" style={{ marginTop: 14, marginBottom: 0 }}>
            <button
              type="button"
              className={`tab-btn ${tab === "unlock" ? "active" : ""}`}
              onClick={() => switchTab("unlock")}
            >
              Apri Vault
            </button>
            <button
              type="button"
              className={`tab-btn ${tab === "create" ? "active" : ""}`}
              onClick={() => switchTab("create")}
            >
              Crea Nuovo Vault
            </button>
            <button
              type="button"
              className={`tab-btn ${tab === "restore" ? "active" : ""}`}
              onClick={() => switchTab("restore")}
            >
              Ripristina Backup
            </button>
          </div>
        </div>

        <div className="vault-card-body">
          {error && (
            <div className="alert alert-error">
              <AlertCircle size={16} style={{ flexShrink: 0, marginTop: 1 }} />
              <span>{error}</span>
            </div>
          )}

          {tab === "unlock" && (
            <form onSubmit={handleUnlock} className="stack-sm">
              <div className="field">
                <label htmlFor="unlock-path">
                  File Vault (.renarvault — compatibile anche con .moneyvault v0.1.0)
                </label>
                <div className="input-row">
                  <input
                    id="unlock-path"
                    className="input"
                    type="text"
                    value={unlockPath}
                    onChange={(e) => setUnlockPath(e.target.value)}
                    placeholder="Seleziona il file .renarvault o .moneyvault..."
                  />
                  <button
                    type="button"
                    className="btn"
                    onClick={handlePickOpenVault}
                    disabled={busy}
                  >
                    <FolderOpen size={15} />
                    Sfoglia
                  </button>
                </div>
              </div>

              <div className="field">
                <label htmlFor="unlock-password">Master Password</label>
                <input
                  id="unlock-password"
                  className="input"
                  type="password"
                  value={unlockPassword}
                  onChange={(e) => setUnlockPassword(e.target.value)}
                  placeholder="Inserisci la password del vault"
                  autoFocus
                />
              </div>

              <button type="submit" className="btn btn-primary" disabled={busy} style={{ marginTop: 6 }}>
                <KeyRound size={15} />
                {busy ? "Sblocco in corso..." : "Sblocca Vault"}
              </button>
            </form>
          )}

          {tab === "create" && (
            <form onSubmit={handleCreate} className="stack-sm">
              <div className="field">
                <label htmlFor="create-path">Percorso nuovo Vault (.renarvault)</label>
                <div className="input-row">
                  <input
                    id="create-path"
                    className="input"
                    type="text"
                    value={createPath}
                    onChange={(e) => setCreatePath(e.target.value)}
                    placeholder="Es. C:\Documenti\Finanze.renarvault"
                  />
                  <button
                    type="button"
                    className="btn"
                    onClick={() => handlePickCreateVault(false)}
                    disabled={busy}
                  >
                    <FolderOpen size={15} />
                    Scegli
                  </button>
                </div>
              </div>

              <div className="field">
                <label htmlFor="create-password">Master Password (minimo 8 caratteri)</label>
                <input
                  id="create-password"
                  className="input"
                  type="password"
                  value={createPassword}
                  onChange={(e) => setCreatePassword(e.target.value)}
                  placeholder="Almeno 8 caratteri"
                />
              </div>

              <div className="field">
                <label htmlFor="create-confirm">Conferma Master Password</label>
                <input
                  id="create-confirm"
                  className="input"
                  type="password"
                  value={createConfirm}
                  onChange={(e) => setCreateConfirm(e.target.value)}
                  placeholder="Ripeti la password"
                />
              </div>

              <button type="submit" className="btn btn-primary" disabled={busy} style={{ marginTop: 6 }}>
                <PlusCircle size={15} />
                {busy ? "Creazione in corso..." : "Crea e Apri Vault"}
              </button>
            </form>
          )}

          {tab === "restore" && (
            <form onSubmit={handleRestore} className="stack-sm">
              <div className="field">
                <label htmlFor="restore-backup-path">
                  File di Backup (.renarbak — compatibile anche con .moneybak v0.1.0)
                </label>
                <div className="input-row">
                  <input
                    id="restore-backup-path"
                    className="input"
                    type="text"
                    value={backupPath}
                    onChange={(e) => setBackupPath(e.target.value)}
                    placeholder="Seleziona il file .renarbak o .moneybak..."
                  />
                  <button
                    type="button"
                    className="btn"
                    onClick={handlePickBackup}
                    disabled={busy}
                  >
                    <FolderOpen size={15} />
                    Sfoglia
                  </button>
                </div>
              </div>

              <div className="field">
                <label htmlFor="restore-password">Password del Backup</label>
                <input
                  id="restore-password"
                  className="input"
                  type="password"
                  value={backupPassword}
                  onChange={(e) => setBackupPassword(e.target.value)}
                  placeholder="Password usata per il vault"
                />
              </div>

              <div className="field">
                <label htmlFor="restore-target-path">
                  Percorso destinazione Vault (opzionale)
                </label>
                <div className="input-row">
                  <input
                    id="restore-target-path"
                    className="input"
                    type="text"
                    value={restoreTargetPath}
                    onChange={(e) => setRestoreTargetPath(e.target.value)}
                    placeholder="Lascia vuoto per percorso predefinito"
                  />
                  <button
                    type="button"
                    className="btn"
                    onClick={() => handlePickCreateVault(true)}
                    disabled={busy}
                  >
                    <FolderOpen size={15} />
                    Scegli
                  </button>
                </div>
              </div>

              <button type="submit" className="btn btn-primary" disabled={busy} style={{ marginTop: 6 }}>
                <RotateCcw size={15} />
                {busy ? "Ripristino in corso..." : "Ripristina Backup"}
              </button>
            </form>
          )}

          <div
            style={{
              display: "flex",
              alignItems: "center",
              gap: 6,
              fontSize: 12,
              color: "var(--accent)",
              background: "var(--accent-soft)",
              border: "1px solid var(--accent-border)",
              borderRadius: "var(--radius-sm)",
              padding: "8px 10px",
              marginTop: 4,
            }}
          >
            <ShieldCheck size={15} />
            <span>Nessuna connessione di rete: tutti i dati restano cifrati sul tuo dispositivo.</span>
          </div>

          {!isTauriRuntime() && (
            <button
              type="button"
              className="btn"
              style={{ width: "100%", marginTop: 6, fontSize: 12 }}
              onClick={() => onUnlocked(enableBrowserPreview())}
            >
              <Eye size={14} />
              Modalità Anteprima Browser (dati dimostrativi)
            </button>
          )}

          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              paddingTop: 10,
              marginTop: 4,
              borderTop: "1px solid var(--border)",
              fontSize: 11,
              color: "var(--text-muted)",
            }}
          >
            <span>Renar v{APP_VERSION} • © 2026 aqproject</span>
            <img
              src={aqprojectLogoLight}
              alt="aqproject"
              style={{ height: 22, width: "auto", opacity: 0.85 }}
            />
          </div>
        </div>
      </div>
    </div>
  );
}
