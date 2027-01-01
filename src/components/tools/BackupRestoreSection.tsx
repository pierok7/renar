import { FormEvent, useState } from "react";
import { RotateCcw, Shield } from "lucide-react";
import { BackupResult, moneyApi, VaultStatus } from "../../types/money";
import { extractErrorMessage } from "../../utils/format";

interface BackupRestoreSectionProps {
  onDataChanged: (msg?: string) => void;
  onVaultRestored: (status: VaultStatus) => void;
  onError: (msg: string) => void;
}

export function BackupRestoreSection({
  onDataChanged,
  onVaultRestored,
  onError,
}: BackupRestoreSectionProps) {
  const [backingUp, setBackingUp] = useState(false);
  const [lastBackup, setLastBackup] = useState<BackupResult | null>(null);
  const [restorePath, setRestorePath] = useState("");
  const [restorePassword, setRestorePassword] = useState("");
  const [restoreTarget, setRestoreTarget] = useState("");
  const [restoring, setRestoring] = useState(false);

  const handleCreateBackup = async () => {
    setBackingUp(true);
    try {
      const bakPath = await moneyApi.pickBackupFile("save");
      if (!bakPath) return;
      const res = await moneyApi.createBackup(bakPath);
      setLastBackup(res);
      onDataChanged("Backup cifrato .renarbak creato con successo.");
    } catch (err) {
      onError(extractErrorMessage(err));
    } finally {
      setBackingUp(false);
    }
  };

  const handleRestoreBackup = async (e: FormEvent) => {
    e.preventDefault();
    if (!restorePath.trim()) {
      onError("Seleziona un file .renarbak (o .moneybak) da ripristinare.");
      return;
    }
    if (!restorePassword) {
      onError("Inserisci la password del backup.");
      return;
    }
    setRestoring(true);
    try {
      const status = await moneyApi.restoreBackup(
        restorePath.trim(),
        restorePassword,
        restoreTarget.trim() ? restoreTarget.trim() : null
      );
      setRestorePassword("");
      onVaultRestored(status);
    } catch (err) {
      onError(extractErrorMessage(err));
    } finally {
      setRestoring(false);
    }
  };

  return (
    <div className="dashboard-grid">
      <div className="card">
        <div className="card-header">
          <span className="card-title">
            <Shield size={16} />
            Backup Cifrato (.renarbak)
          </span>
        </div>
        <div className="card-body stack-sm">
          <p className="text-secondary" style={{ fontSize: 13 }}>
            Crea una copia di sicurezza cifrata con la tua Master Password e
            verificabile tramite impronta SHA-256.
          </p>
          <button
            type="button"
            className="btn btn-primary"
            disabled={backingUp}
            onClick={handleCreateBackup}
          >
            <Shield size={14} />
            {backingUp ? "Creazione backup..." : "Crea Backup Cifrato (.renarbak)"}
          </button>
          {lastBackup && (
            <div className="alert alert-success" style={{ flexDirection: "column" }}>
              <div>
                <strong>Backup creato:</strong> <code>{lastBackup.path}</code>
              </div>
              <div style={{ fontSize: 11 }}>
                Dimensione: {(lastBackup.size_bytes / 1024).toFixed(1)} KB • SHA-256:{" "}
                <code>{lastBackup.sha256_hex.slice(0, 20)}...</code>
              </div>
            </div>
          )}
        </div>
      </div>

      <div className="card">
        <div className="card-header">
          <span className="card-title">
            <RotateCcw size={16} />
            Ripristina da Backup (.renarbak)
          </span>
        </div>
        <div className="card-body">
          <form onSubmit={handleRestoreBackup} className="stack-sm">
            <div className="field">
              <label htmlFor="tools-bak-path">
                File Backup (.renarbak o .moneybak v0.1.0)
              </label>
              <div className="input-row">
                <input
                  id="tools-bak-path"
                  className="input"
                  type="text"
                  value={restorePath}
                  onChange={(e) => setRestorePath(e.target.value)}
                  placeholder="Seleziona .renarbak o .moneybak..."
                />
                <button
                  type="button"
                  className="btn"
                  onClick={async () => {
                    const p = await moneyApi.pickBackupFile("open");
                    if (p) setRestorePath(p);
                  }}
                >
                  Sfoglia
                </button>
              </div>
            </div>

            <div className="field">
              <label htmlFor="tools-bak-pwd">Password del Backup</label>
              <input
                id="tools-bak-pwd"
                className="input"
                type="password"
                value={restorePassword}
                onChange={(e) => setRestorePassword(e.target.value)}
              />
            </div>

            <div className="field">
              <label htmlFor="tools-bak-target">
                Percorso destinazione Vault (opzionale)
              </label>
              <div className="input-row">
                <input
                  id="tools-bak-target"
                  className="input"
                  type="text"
                  value={restoreTarget}
                  onChange={(e) => setRestoreTarget(e.target.value)}
                  placeholder="Lascia vuoto per predefinito"
                />
                <button
                  type="button"
                  className="btn"
                  onClick={async () => {
                    const p = await moneyApi.pickVaultFile("create");
                    if (p) setRestoreTarget(p);
                  }}
                >
                  Scegli
                </button>
              </div>
            </div>

            <button
              type="submit"
              className="btn btn-secondary"
              disabled={restoring}
            >
              <RotateCcw size={14} />
              {restoring ? "Ripristino..." : "Ripristina Backup"}
            </button>
          </form>
        </div>
      </div>
    </div>
  );
}
