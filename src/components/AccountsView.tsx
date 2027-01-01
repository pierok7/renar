import { FormEvent, useEffect, useState } from "react";
import {
  Archive,
  ArchiveRestore,
  Edit2,
  Landmark,
  Plus,
  Trash2,
  X,
} from "lucide-react";
import {
  Account,
  AccountSummary,
  AccountType,
  CurrencyTotal,
  moneyApi,
} from "../types/money";
import {
  ACCOUNT_TYPE_LABELS,
  centsToInputString,
  extractErrorMessage,
  formatCurrency,
  parseAmountToCents,
  SUPPORTED_CURRENCIES,
} from "../utils/format";

interface AccountsViewProps {
  refreshToken: number;
  onOpenAccountLedger: (accountId: number) => void;
  onDataChanged: (msg?: string) => void;
  onError: (msg: string) => void;
}

export function AccountsView({
  refreshToken,
  onOpenAccountLedger,
  onDataChanged,
  onError,
}: AccountsViewProps) {
  const [summaries, setSummaries] = useState<AccountSummary[]>([]);
  const [totalsByCurrency, setTotalsByCurrency] = useState<CurrencyTotal[]>([]);
  const [showArchived, setShowArchived] = useState(false);
  const [loading, setLoading] = useState(true);

  const [modalOpen, setModalOpen] = useState(false);
  const [editingAccount, setEditingAccount] = useState<Account | null>(null);
  const [name, setName] = useState("");
  const [accountType, setAccountType] = useState<AccountType>("checking");
  const [currency, setCurrency] = useState("EUR");
  const [accountNumber, setAccountNumber] = useState("");
  const [initialBalanceStr, setInitialBalanceStr] = useState("0,00");
  const [busy, setBusy] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    const load = async () => {
      setLoading(true);
      try {
        const rep = await moneyApi.getAccountsSummary();
        if (cancelled) return;
        setSummaries(rep.accounts);
        setTotalsByCurrency(rep.totals_by_currency);
      } catch (err) {
        if (!cancelled) onError(extractErrorMessage(err));
      } finally {
        if (!cancelled) setLoading(false);
      }
    };
    load();
    return () => {
      cancelled = true;
    };
  }, [refreshToken, onError]);

  const openCreate = () => {
    setEditingAccount(null);
    setName("");
    setAccountType("checking");
    setCurrency("EUR");
    setAccountNumber("");
    setInitialBalanceStr("0,00");
    setFormError(null);
    setModalOpen(true);
  };

  const openEdit = (acc: Account) => {
    setEditingAccount(acc);
    setName(acc.name);
    setAccountType(acc.account_type);
    setCurrency(acc.currency);
    setAccountNumber(acc.account_number ?? "");
    setInitialBalanceStr(centsToInputString(acc.initial_balance_cents));
    setFormError(null);
    setModalOpen(true);
  };

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    setFormError(null);

    if (!name.trim()) {
      setFormError("Inserisci il nome del conto.");
      return;
    }
    const parsed = parseAmountToCents(initialBalanceStr);
    if (parsed === null) {
      setFormError("Saldo iniziale non valido (es. 1000,00).");
      return;
    }

    setBusy(true);
    try {
      if (editingAccount) {
        await moneyApi.updateAccount({
          id: editingAccount.id,
          name: name.trim(),
          account_type: accountType,
          currency: currency.trim().toUpperCase() || "EUR",
          account_number: accountNumber.trim() || null,
          initial_balance_cents: parsed,
          is_archived: editingAccount.is_archived,
        });
        onDataChanged("Conto aggiornato.");
      } else {
        await moneyApi.createAccount({
          name: name.trim(),
          account_type: accountType,
          currency: currency.trim().toUpperCase() || "EUR",
          account_number: accountNumber.trim() || null,
          initial_balance_cents: parsed,
        });
        onDataChanged("Conto creato.");
      }
      setModalOpen(false);
    } catch (err) {
      setFormError(extractErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleArchiveToggle = async (acc: Account) => {
    try {
      await moneyApi.archiveAccount(acc.id, !acc.is_archived);
      onDataChanged(
        acc.is_archived ? `Conto "${acc.name}" ripristinato.` : `Conto "${acc.name}" archiviato.`
      );
    } catch (err) {
      onError(extractErrorMessage(err));
    }
  };

  const handleDelete = async (acc: Account) => {
    if (
      !window.confirm(
        `Eliminare definitivamente il conto "${acc.name}"? L'operazione non è reversibile.\n\nNota: se il conto ha giroconti collegati ad altri conti, l'eliminazione sarà bloccata per preservare l'integrità contabile (puoi archiviarlo).`
      )
    ) {
      return;
    }
    try {
      await moneyApi.deleteAccount(acc.id);
      onDataChanged(`Conto "${acc.name}" eliminato.`);
    } catch (err) {
      onError(extractErrorMessage(err));
    }
  };

  const visibleAccounts = summaries.filter(
    (s) => showArchived || !s.account.is_archived
  );

  return (
    <div className="stack-md">
      <div className="card">
        <div className="card-header">
          <div className="card-title" style={{ flexWrap: "wrap" }}>
            <Landmark size={16} />
            <span>Elenco Conti</span>
            {totalsByCurrency.length === 0 ? (
              <span className="badge badge-neutral num">
                Patrimonio Netto: {formatCurrency(0, "EUR")}
              </span>
            ) : (
              totalsByCurrency.map((tot) => (
                <span key={tot.currency} className="badge badge-neutral num">
                  {tot.currency}: {formatCurrency(tot.total_balance_cents, tot.currency)}
                </span>
              ))
            )}
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <label
              style={{
                display: "flex",
                alignItems: "center",
                gap: 6,
                fontSize: 12,
                color: "var(--text-secondary)",
                cursor: "pointer",
              }}
            >
              <input
                type="checkbox"
                checked={showArchived}
                onChange={(e) => setShowArchived(e.target.checked)}
              />
              Mostra archiviati
            </label>
            <button type="button" className="btn btn-primary" onClick={openCreate}>
              <Plus size={15} />
              Nuovo Conto
            </button>
          </div>
        </div>

        <div className="table-wrap">
          {loading && summaries.length === 0 ? (
            <div className="empty-state">Caricamento conti...</div>
          ) : visibleAccounts.length === 0 ? (
            <div className="empty-state">
              Nessun conto trovato. Crea un nuovo conto per iniziare.
            </div>
          ) : (
            <table className="ledger-table">
              <thead>
                <tr>
                  <th>Nome Conto</th>
                  <th>Tipologia</th>
                  <th>Valuta</th>
                  <th className="right">Movimenti</th>
                  <th className="right">Saldo Riconciliato</th>
                  <th className="right">Saldo Attuale</th>
                  <th className="right">Azioni</th>
                </tr>
              </thead>
              <tbody>
                {visibleAccounts.map((item) => {
                  const { account } = item;
                  return (
                    <tr
                      key={account.id}
                      style={{ opacity: account.is_archived ? 0.6 : 1 }}
                    >
                      <td>
                        <button
                          type="button"
                          onClick={() => onOpenAccountLedger(account.id)}
                          style={{
                            background: "none",
                            border: "none",
                            color: "var(--accent)",
                            fontWeight: 600,
                            cursor: "pointer",
                            textAlign: "left",
                            padding: 0,
                          }}
                        >
                          {account.name}
                        </button>
                        {account.is_archived && (
                          <span className="badge badge-neutral" style={{ marginLeft: 8 }}>
                            Archiviato
                          </span>
                        )}
                        {account.account_number && (
                          <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 2 }}>
                            N° {account.account_number}
                          </div>
                        )}
                      </td>
                      <td>{ACCOUNT_TYPE_LABELS[account.account_type]}</td>
                      <td>{account.currency}</td>
                      <td className="right num">{item.transaction_count}</td>
                      <td className="right num text-secondary">
                        {formatCurrency(item.reconciled_balance_cents, account.currency)}
                      </td>
                      <td
                        className={`right num ${
                          item.current_balance_cents >= 0
                            ? "text-income"
                            : "text-expense"
                        }`}
                        style={{ fontWeight: 700 }}
                      >
                        {formatCurrency(item.current_balance_cents, account.currency)}
                      </td>
                      <td className="right">
                        <div style={{ display: "inline-flex", gap: 4 }}>
                          <button
                            type="button"
                            className="btn-icon"
                            title="Modifica conto"
                            onClick={() => openEdit(account)}
                          >
                            <Edit2 size={14} />
                          </button>
                          <button
                            type="button"
                            className="btn-icon"
                            title={account.is_archived ? "Ripristina conto" : "Archivia conto"}
                            onClick={() => handleArchiveToggle(account)}
                          >
                            {account.is_archived ? (
                              <ArchiveRestore size={14} />
                            ) : (
                              <Archive size={14} />
                            )}
                          </button>
                          <button
                            type="button"
                            className="btn-icon danger"
                            title="Elimina conto"
                            onClick={() => handleDelete(account)}
                          >
                            <Trash2 size={14} />
                          </button>
                        </div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
      </div>

      {modalOpen && (
        <div className="modal-backdrop" onClick={() => setModalOpen(false)}>
          <div className="modal-card" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <h3>{editingAccount ? "Modifica Conto" : "Nuovo Conto"}</h3>
              <button
                type="button"
                className="btn-icon"
                onClick={() => setModalOpen(false)}
              >
                <X size={18} />
              </button>
            </div>
            <form onSubmit={handleSubmit}>
              <div className="modal-body">
                {formError && <div className="alert alert-error">{formError}</div>}

                <div className="field">
                  <label htmlFor="acc-name">Nome Conto</label>
                  <input
                    id="acc-name"
                    className="input"
                    type="text"
                    value={name}
                    onChange={(e) => setName(e.target.value)}
                    placeholder="Es. Intesa Sanpaolo, Carta Oro, Contanti..."
                    autoFocus
                  />
                </div>

                <div className="form-grid-2">
                  <div className="field">
                    <label htmlFor="acc-type">Tipologia</label>
                    <select
                      id="acc-type"
                      className="select"
                      value={accountType}
                      onChange={(e) => setAccountType(e.target.value as AccountType)}
                    >
                      {(Object.keys(ACCOUNT_TYPE_LABELS) as AccountType[]).map(
                        (t) => (
                          <option key={t} value={t}>
                            {ACCOUNT_TYPE_LABELS[t]}
                          </option>
                        )
                      )}
                    </select>
                  </div>

                  <div className="field">
                    <label htmlFor="acc-currency">Valuta</label>
                    <select
                      id="acc-currency"
                      className="select"
                      value={currency}
                      onChange={(e) => setCurrency(e.target.value)}
                    >
                      {SUPPORTED_CURRENCIES.map((c) => (
                        <option key={c.code} value={c.code}>
                          {c.label}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>

                <div className="form-grid-2">
                  <div className="field">
                    <label htmlFor="acc-number">Numero Conto / IBAN (opzionale)</label>
                    <input
                      id="acc-number"
                      className="input"
                      type="text"
                      value={accountNumber}
                      onChange={(e) => setAccountNumber(e.target.value)}
                      placeholder="Es. IT60 X054... o N° 12345"
                    />
                  </div>

                  <div className="field">
                    <label htmlFor="acc-init">Saldo Iniziale</label>
                    <input
                      id="acc-init"
                      className="input num"
                      type="text"
                      value={initialBalanceStr}
                      onChange={(e) => setInitialBalanceStr(e.target.value)}
                      placeholder="0,00"
                    />
                  </div>
                </div>
              </div>

              <div className="modal-footer">
                <button
                  type="button"
                  className="btn"
                  onClick={() => setModalOpen(false)}
                  disabled={busy}
                >
                  Annulla
                </button>
                <button type="submit" className="btn btn-primary" disabled={busy}>
                  {busy ? "Salvataggio..." : editingAccount ? "Salva" : "Crea Conto"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}
    </div>
  );
}
