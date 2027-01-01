import { FormEvent, useState } from "react";
import { X } from "lucide-react";
import {
  Account,
  Category,
  moneyApi,
  Transaction,
  TransactionStatus,
} from "../types/money";
import {
  centsToInputString,
  extractErrorMessage,
  parseAmountToCents,
  STATUS_LABELS,
  todayIso,
} from "../utils/format";

interface TransactionModalProps {
  accounts: Account[];
  categories: Category[];
  initialTransaction?: Transaction | null;
  defaultAccountId?: number | null;
  onClose: () => void;
  onSaved: (message: string) => void;
}

export function TransactionModal({
  accounts,
  categories,
  initialTransaction,
  defaultAccountId,
  onClose,
  onSaved,
}: TransactionModalProps) {
  const isEdit = Boolean(initialTransaction);
  const activeAccounts = accounts.filter(
    (a) => !a.is_archived || a.id === initialTransaction?.account_id
  );

  const initialKind: "expense" | "income" = initialTransaction
    ? initialTransaction.amount_cents >= 0
      ? "income"
      : "expense"
    : "expense";

  const [kind, setKind] = useState<"expense" | "income">(initialKind);
  const [accountId, setAccountId] = useState<number>(
    initialTransaction?.account_id ??
      defaultAccountId ??
      activeAccounts[0]?.id ??
      0
  );
  const [amountStr, setAmountStr] = useState<string>(
    initialTransaction
      ? centsToInputString(Math.abs(initialTransaction.amount_cents))
      : ""
  );
  const [date, setDate] = useState<string>(initialTransaction?.date ?? todayIso());
  const [payee, setPayee] = useState<string>(initialTransaction?.payee ?? "");
  const [categoryId, setCategoryId] = useState<string>(
    initialTransaction?.category_id != null
      ? String(initialTransaction.category_id)
      : ""
  );
  const [status, setStatus] = useState<TransactionStatus>(
    initialTransaction?.status ?? "unverified"
  );
  const [notes, setNotes] = useState<string>(initialTransaction?.notes ?? "");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const filteredCategories = categories.filter(
    (c) => c.kind === kind || c.id === Number(categoryId)
  );

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);

    if (!accountId) {
      setError("Seleziona un conto valido.");
      return;
    }
    const parsed = parseAmountToCents(amountStr);
    if (parsed === null || parsed === 0) {
      setError("Inserisci un importo valido diverso da zero (es. 25,50).");
      return;
    }
    if (!date) {
      setError("Inserisci una data valida.");
      return;
    }
    if (!payee.trim()) {
      setError("Inserisci il beneficiario o la descrizione.");
      return;
    }

    const absCents = Math.abs(parsed);
    const signedCents = kind === "expense" ? -absCents : absCents;
    const catId = categoryId ? Number(categoryId) : null;

    setBusy(true);
    try {
      if (initialTransaction) {
        await moneyApi.updateTransaction({
          id: initialTransaction.id,
          account_id: accountId,
          category_id: catId,
          amount_cents: signedCents,
          date,
          payee: payee.trim(),
          notes: notes.trim(),
          status,
        });
        onSaved("Movimento aggiornato.");
      } else {
        await moneyApi.createTransaction({
          account_id: accountId,
          category_id: catId,
          amount_cents: signedCents,
          date,
          payee: payee.trim(),
          notes: notes.trim() || null,
          status,
        });
        onSaved("Movimento registrato.");
      }
    } catch (err) {
      setError(extractErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h3>{isEdit ? "Modifica Movimento" : "Nuovo Movimento"}</h3>
          <button type="button" className="btn-icon" onClick={onClose} aria-label="Chiudi">
            <X size={18} />
          </button>
        </div>

        <form onSubmit={handleSubmit}>
          <div className="modal-body">
            {error && <div className="alert alert-error">{error}</div>}

            {initialTransaction?.transfer_peer_id != null && (
              <div className="alert alert-info">
                Questo movimento fa parte di un giroconto collegato.
              </div>
            )}

            <div style={{ display: "flex", gap: 8 }}>
              <button
                type="button"
                className={`btn ${kind === "expense" ? "btn-danger" : ""}`}
                style={{ flex: 1 }}
                onClick={() => setKind("expense")}
              >
                Uscita (-)
              </button>
              <button
                type="button"
                className={`btn ${kind === "income" ? "btn-primary" : ""}`}
                style={{ flex: 1 }}
                onClick={() => setKind("income")}
              >
                Entrata (+)
              </button>
            </div>

            <div className="form-grid-2">
              <div className="field">
                <label htmlFor="tx-account">Conto</label>
                <select
                  id="tx-account"
                  className="select"
                  value={accountId}
                  onChange={(e) => setAccountId(Number(e.target.value))}
                >
                  {activeAccounts.map((a) => (
                    <option key={a.id} value={a.id}>
                      {a.name} ({a.currency})
                    </option>
                  ))}
                </select>
              </div>

              <div className="field">
                <label htmlFor="tx-amount">Importo</label>
                <input
                  id="tx-amount"
                  className="input num"
                  type="text"
                  value={amountStr}
                  onChange={(e) => setAmountStr(e.target.value)}
                  placeholder="0,00"
                  autoFocus
                />
              </div>
            </div>

            <div className="form-grid-2">
              <div className="field">
                <label htmlFor="tx-date">Data</label>
                <input
                  id="tx-date"
                  className="input"
                  type="date"
                  value={date}
                  onChange={(e) => setDate(e.target.value)}
                />
              </div>

              <div className="field">
                <label htmlFor="tx-status">Stato Riconciliazione</label>
                <select
                  id="tx-status"
                  className="select"
                  value={status}
                  onChange={(e) => setStatus(e.target.value as TransactionStatus)}
                >
                  {(Object.keys(STATUS_LABELS) as TransactionStatus[]).map((st) => (
                    <option key={st} value={st}>
                      {STATUS_LABELS[st]}
                    </option>
                  ))}
                </select>
              </div>
            </div>

            <div className="field">
              <label htmlFor="tx-payee">Beneficiario / Descrizione</label>
              <input
                id="tx-payee"
                className="input"
                type="text"
                value={payee}
                onChange={(e) => setPayee(e.target.value)}
                placeholder="Es. Supermercato, Stipendio, Bolletta Luce..."
              />
            </div>

            <div className="field">
              <label htmlFor="tx-category">Categoria</label>
              <select
                id="tx-category"
                className="select"
                value={categoryId}
                onChange={(e) => setCategoryId(e.target.value)}
              >
                <option value="">— Senza categoria —</option>
                {filteredCategories.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name}
                  </option>
                ))}
              </select>
            </div>

            <div className="field">
              <label htmlFor="tx-notes">Note</label>
              <textarea
                id="tx-notes"
                className="textarea"
                rows={2}
                value={notes}
                onChange={(e) => setNotes(e.target.value)}
                placeholder="Dettagli aggiuntivi opzionali..."
              />
            </div>
          </div>

          <div className="modal-footer">
            <button type="button" className="btn" onClick={onClose} disabled={busy}>
              Annulla
            </button>
            <button type="submit" className="btn btn-primary" disabled={busy}>
              {busy ? "Salvataggio..." : isEdit ? "Salva Modifiche" : "Registra Movimento"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

interface TransferModalProps {
  accounts: Account[];
  categories: Category[];
  onClose: () => void;
  onSaved: (message: string) => void;
}

export function TransferModal({
  accounts,
  categories,
  onClose,
  onSaved,
}: TransferModalProps) {
  const activeAccounts = accounts.filter((a) => !a.is_archived);
  const [fromAccountId, setFromAccountId] = useState<number>(
    activeAccounts[0]?.id ?? 0
  );
  const [toAccountId, setToAccountId] = useState<number>(
    activeAccounts[1]?.id ?? activeAccounts[0]?.id ?? 0
  );
  const [amountStr, setAmountStr] = useState("");
  const [date, setDate] = useState(todayIso());
  const [payee, setPayee] = useState("Giroconto");
  const [categoryId, setCategoryId] = useState("");
  const [status, setStatus] = useState<TransactionStatus>("verified");
  const [notes, setNotes] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const transferCategories = categories.filter((c) => c.kind === "transfer");

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);

    if (!fromAccountId || !toAccountId) {
      setError("Seleziona entrambi i conti.");
      return;
    }
    if (fromAccountId === toAccountId) {
      setError("Il conto di origine e quello di destinazione devono essere diversi.");
      return;
    }
    const fromAcc = activeAccounts.find((a) => a.id === fromAccountId);
    const toAcc = activeAccounts.find((a) => a.id === toAccountId);
    if (
      fromAcc &&
      toAcc &&
      fromAcc.currency.toUpperCase() !== toAcc.currency.toUpperCase()
    ) {
      setError(
        `Giroconto non consentito tra valute diverse (${fromAcc.currency} → ${toAcc.currency}).`
      );
      return;
    }
    const parsed = parseAmountToCents(amountStr);
    if (parsed === null || parsed <= 0) {
      setError("Inserisci un importo positivo valido (es. 150,00).");
      return;
    }
    if (!date) {
      setError("Inserisci una data valida.");
      return;
    }

    setBusy(true);
    try {
      await moneyApi.createTransfer({
        from_account_id: fromAccountId,
        to_account_id: toAccountId,
        category_id: categoryId ? Number(categoryId) : null,
        amount_cents: Math.abs(parsed),
        date,
        payee: payee.trim() || "Giroconto",
        notes: notes.trim() || null,
        status,
      });
      onSaved("Giroconto registrato.");
    } catch (err) {
      setError(extractErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h3>Nuovo Giroconto</h3>
          <button type="button" className="btn-icon" onClick={onClose} aria-label="Chiudi">
            <X size={18} />
          </button>
        </div>

        <form onSubmit={handleSubmit}>
          <div className="modal-body">
            {error && <div className="alert alert-error">{error}</div>}

            {activeAccounts.length < 2 && (
              <div className="alert alert-warning">
                Servono almeno 2 conti attivi per effettuare un giroconto.
              </div>
            )}

            <div className="form-grid-2">
              <div className="field">
                <label htmlFor="tr-from">Da Conto</label>
                <select
                  id="tr-from"
                  className="select"
                  value={fromAccountId}
                  onChange={(e) => setFromAccountId(Number(e.target.value))}
                >
                  {activeAccounts.map((a) => (
                    <option key={a.id} value={a.id}>
                      {a.name}
                    </option>
                  ))}
                </select>
              </div>

              <div className="field">
                <label htmlFor="tr-to">A Conto</label>
                <select
                  id="tr-to"
                  className="select"
                  value={toAccountId}
                  onChange={(e) => setToAccountId(Number(e.target.value))}
                >
                  {activeAccounts.map((a) => (
                    <option key={a.id} value={a.id}>
                      {a.name}
                    </option>
                  ))}
                </select>
              </div>
            </div>

            <div className="form-grid-2">
              <div className="field">
                <label htmlFor="tr-amount">Importo</label>
                <input
                  id="tr-amount"
                  className="input num"
                  type="text"
                  value={amountStr}
                  onChange={(e) => setAmountStr(e.target.value)}
                  placeholder="0,00"
                  autoFocus
                />
              </div>

              <div className="field">
                <label htmlFor="tr-date">Data</label>
                <input
                  id="tr-date"
                  className="input"
                  type="date"
                  value={date}
                  onChange={(e) => setDate(e.target.value)}
                />
              </div>
            </div>

            <div className="form-grid-2">
              <div className="field">
                <label htmlFor="tr-payee">Descrizione</label>
                <input
                  id="tr-payee"
                  className="input"
                  type="text"
                  value={payee}
                  onChange={(e) => setPayee(e.target.value)}
                />
              </div>

              <div className="field">
                <label htmlFor="tr-status">Stato</label>
                <select
                  id="tr-status"
                  className="select"
                  value={status}
                  onChange={(e) => setStatus(e.target.value as TransactionStatus)}
                >
                  {(Object.keys(STATUS_LABELS) as TransactionStatus[]).map((st) => (
                    <option key={st} value={st}>
                      {STATUS_LABELS[st]}
                    </option>
                  ))}
                </select>
              </div>
            </div>

            {transferCategories.length > 0 && (
              <div className="field">
                <label htmlFor="tr-category">Categoria (opzionale)</label>
                <select
                  id="tr-category"
                  className="select"
                  value={categoryId}
                  onChange={(e) => setCategoryId(e.target.value)}
                >
                  <option value="">— Nessuna —</option>
                  {transferCategories.map((c) => (
                    <option key={c.id} value={c.id}>
                      {c.name}
                    </option>
                  ))}
                </select>
              </div>
            )}

            <div className="field">
              <label htmlFor="tr-notes">Note</label>
              <textarea
                id="tr-notes"
                className="textarea"
                rows={2}
                value={notes}
                onChange={(e) => setNotes(e.target.value)}
              />
            </div>
          </div>

          <div className="modal-footer">
            <button type="button" className="btn" onClick={onClose} disabled={busy}>
              Annulla
            </button>
            <button
              type="submit"
              className="btn btn-primary"
              disabled={busy || activeAccounts.length < 2}
            >
              {busy ? "Registrazione..." : "Esegui Giroconto"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
