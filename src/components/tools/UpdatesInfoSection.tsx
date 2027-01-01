import { useState } from "react";
import { Info, RefreshCw } from "lucide-react";
import { APP_VERSION } from "../../utils/appVersion";
import { isTauriRuntime } from "../../utils/browserPreview";
import { extractErrorMessage } from "../../utils/format";
import renarLogoLight from "../../assets/renar-logo-light.png";
import aqprojectLogoLight from "../../assets/aqproject-logo-light.png";

export function UpdatesInfoSection() {
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateMessage, setUpdateMessage] = useState<{
    kind: "info" | "success" | "warning";
    text: string;
  } | null>(null);

  const handleCheckUpdates = async () => {
    if (!isTauriRuntime()) {
      setUpdateMessage({
        kind: "info",
        text: "Verifica aggiornamenti disponibile solo nell'applicazione desktop Renar.",
      });
      return;
    }
    setCheckingUpdate(true);
    setUpdateMessage(null);
    try {
      const { check } = await import("@tauri-apps/plugin-updater");
      const update = await check();
      if (update) {
        setUpdateMessage({
          kind: "success",
          text: `Aggiornamento disponibile: versione ${update.version}.`,
        });
      } else {
        setUpdateMessage({
          kind: "info",
          text: `Renar è già aggiornato all'ultima versione (${APP_VERSION}).`,
        });
      }
    } catch (err) {
      const msg = extractErrorMessage(err);
      setUpdateMessage({
        kind: "warning",
        text: `Impossibile verificare gli aggiornamenti (app offline o server aggiornamenti non configurato): ${msg}`,
      });
    } finally {
      setCheckingUpdate(false);
    }
  };

  return (
    <div className="card">
      <div className="card-header">
        <span className="card-title">
          <Info size={16} />
          Informazioni su Renar
        </span>
        <button
          type="button"
          className="btn"
          disabled={checkingUpdate}
          onClick={handleCheckUpdates}
        >
          <RefreshCw size={14} className={checkingUpdate ? "spin" : ""} />
          {checkingUpdate ? "Controllo in corso..." : "Controlla aggiornamenti"}
        </button>
      </div>
      <div className="card-body stack-sm">
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            flexWrap: "wrap",
            gap: 16,
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 16 }}>
            <img
              src={renarLogoLight}
              alt="Renar"
              style={{ height: 34, width: "auto" }}
            />
            <div>
              <div style={{ fontWeight: 700, fontSize: 14 }}>
                Renar — Versione {APP_VERSION}
              </div>
              <div className="text-secondary" style={{ fontSize: 12 }}>
                © 2026–2027 aqproject — Open Source (GPL-3.0-only) •{" "}
                <code>github.com/pierok7/renar</code> • Contatto:{" "}
                <code>info@aqproject.it</code>
              </div>
              <div className="text-muted" style={{ fontSize: 11, marginTop: 2 }}>
                Applicazione 100% offline. Il controllo aggiornamenti viene eseguito solo su richiesta manuale.
              </div>
            </div>
          </div>
          <img
            src={aqprojectLogoLight}
            alt="aqproject"
            style={{ height: 28, width: "auto", opacity: 0.9 }}
          />
        </div>

        {updateMessage && (
          <div
            className={`alert ${
              updateMessage.kind === "success"
                ? "alert-success"
                : updateMessage.kind === "warning"
                ? "alert-warning"
                : "alert-info"
            }`}
          >
            <span>{updateMessage.text}</span>
          </div>
        )}
      </div>
    </div>
  );
}
