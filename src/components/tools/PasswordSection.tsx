import { FormEvent, useState } from "react";
import { CheckCircle2, KeyRound } from "lucide-react";
import { moneyApi } from "../../types/money";
import { extractErrorMessage } from "../../utils/format";

interface PasswordSectionProps {
  onDataChanged: (msg?: string) => void;
  onError: (msg: string) => void;
}

export function PasswordSection({
  onDataChanged,
  onError,
}: PasswordSectionProps) {
  const [currentPwd, setCurrentPwd] = useState("");
  const [newPwd, setNewPwd] = useState("");
  const [confirmPwd, setConfirmPwd] = useState("");
  const [changingPwd, setChangingPwd] = useState(false);
  const [pwdSuccess, setPwdSuccess] = useState<string | null>(null);

  const handleChangePassword = async (e: FormEvent) => {
    e.preventDefault();
    setPwdSuccess(null);
    if (!currentPwd) {
      onError("Inserisci la password attuale.");
      return;
    }
    if (newPwd.length < 8) {
      onError("La nuova password deve avere almeno 8 caratteri.");
      return;
    }
    if (newPwd !== confirmPwd) {
      onError("La conferma della nuova password non coincide.");
      return;
    }
    setChangingPwd(true);
    try {
      await moneyApi.changePassword(currentPwd, newPwd);
      setCurrentPwd("");
      setNewPwd("");
      setConfirmPwd("");
      setPwdSuccess("Master Password aggiornata con successo.");
      onDataChanged("Master Password aggiornata.");
    } catch (err) {
      onError(extractErrorMessage(err));
    } finally {
      setChangingPwd(false);
    }
  };

  return (
    <div className="card">
      <div className="card-header">
        <span className="card-title">
          <KeyRound size={16} />
          Cambio Master Password
        </span>
      </div>
      <div className="card-body">
        <form onSubmit={handleChangePassword} className="stack-sm">
          {pwdSuccess && (
            <div className="alert alert-success">
              <CheckCircle2 size={15} />
              <span>{pwdSuccess}</span>
            </div>
          )}
          <div className="field">
            <label htmlFor="pwd-curr">Password Attuale</label>
            <input
              id="pwd-curr"
              className="input"
              type="password"
              value={currentPwd}
              onChange={(e) => setCurrentPwd(e.target.value)}
            />
          </div>
          <div className="field">
            <label htmlFor="pwd-new">Nuova Password (min. 8 caratteri)</label>
            <input
              id="pwd-new"
              className="input"
              type="password"
              value={newPwd}
              onChange={(e) => setNewPwd(e.target.value)}
            />
          </div>
          <div className="field">
            <label htmlFor="pwd-conf">Conferma Nuova Password</label>
            <input
              id="pwd-conf"
              className="input"
              type="password"
              value={confirmPwd}
              onChange={(e) => setConfirmPwd(e.target.value)}
            />
          </div>
          <div>
            <button type="submit" className="btn btn-primary" disabled={changingPwd}>
              <KeyRound size={14} />
              {changingPwd ? "Aggiornamento..." : "Aggiorna Master Password"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
