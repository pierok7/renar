import { FormEvent, useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  CalendarClock,
  Edit2,
  Play,
  Plus,
  Trash2,
  X,
} from "lucide-react";
import {
  Account,
  Category,
  moneyApi,
  RecurringFrequency,
  RecurringRule,
  UpcomingRecurringItem,
} from "../types/money";
import {
  centsToInputString,
  extractErrorMessage,
  formatCurrency,
  formatDateIt,
  FREQUENCY_LABELS,
  parseAmountToCents,
  todayIso,
} from "../utils/format";

interface RecurringViewProps {
  accounts: Account[];
  categories: Category[];
  refreshToken: number;
  onDataChanged: (msg?: string) => void;
  onError: (msg: string) => void;
}

export function RecurringView({
  accounts,
  categories,
  refreshToken,
  onDataChanged,
  onError,
}: RecurringViewProps) {
  const [rules, setRules] = useState<RecurringRule[]>([]);
  const [upcomingMap, setUpcomingMap] = useState<
    Map<number, UpcomingRecurringItem>
  >(new Map());
  const [loading, setLoading] = useState(true);
  const [executingId, setExecutingId] = useState<number | null>(null);

  const [modalOpen, setModalOpen] = useState(false);
  const [editingRule, setEditingRule] = useState<RecurringRule | null>(null);
  const [kind, setKind] = useState<"expense" | "income" | "transfer">("expense");
  const [accountId, setAccountId] = useState<number>(accounts[0]?.id ?? 0);
  const [toAccountId, setToAccountId] = useState<string>("");
  const [categoryId, setCategoryId] = useState<string>("");
  const [amountStr, setAmountStr] = useState("");
  const [payee, setPayee] = useState("");
  const [notes, setNotes] = useState("");
  const [frequency, setFrequency] = useState<RecurringFrequency>("monthly");
  const [nextDueDate, setNextDueDate] = useState(todayIso());
  const [isActive, setIsActive] = useState(true);
  const [busy, setBusy] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);

  const accountMap = useMemo(() => {
    const m = new Map<number, Account>();
    accounts.forEach((a) => m.set(a.id, a));
    return m;
  }, [accounts]);

  const categoryMap = useMemo(() => {
    const m = new Map<number, Category>();
    categories.forEach((c) => m.set(c.id, c));
    return m;
  }, [categories]);

  useEffect(() => {
    let cancelled = false;
    const load = async () => {
      setLoading(true);
      try {
        const [allRules, upc] = await Promise.all([
          moneyApi.listRecurringRules(),
          moneyApi.getUpcomingRecurring(30),
        ]);
        if (cancelled) return;
        setRules(allRules);
        const map = new Map<number, UpcomingRecurringItem>();
        upc.forEach((u) => map.set(u.rule.id, u));
        setUpcomingMap(map);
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
    const activeAccs = accounts.filter((a) => !a.is_archived);
    setEditingRule(null);
    setKind("expense");
    setAccountId(activeAccs[0]?.id ?? accounts[0]?.id ?? 0);
    setToAccountId(activeAccs[1] ? String(activeAccs[1].id) : "");
    setCategoryId("");
    setAmountStr("");
    setPayee("");
    setNotes("");
    setFrequency("monthly");
    setNextDueDate(todayIso());
    setIsActive(true);
    setFormError(null);
    setModalOpen(true);
  };

  const openEdit = (r: RecurringRule) => {
    setEditingRule(r);
    if (r.to_account_id != null) setKind("transfer");
    else if (r.amount_cents >= 0) setKind("income");
    else setKind("expense");
    setAccountId(r.account_id);
    setToAccountId(r.to_account_id != null ? String(r.to_account_id) : "");
    setCategoryId(r.category_id != null ? String(r.category_id) : "");
    setAmountStr(centsToInputString(Math.abs(r.amount_cents)));
    setPayee(r.payee);
    setNotes(r.notes);
    setFrequency(r.frequency);
    setNextDueDate(r.next_due_date);
    setIsActive(r.is_active);
    setFormError(null);
    setModalOpen(true);
  };

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    setFormError(null);

    if (!accountId) {
      setFormError("Seleziona un conto.");
      return;
    }
    if (kind === "transfer") {
      if (!toAccountId || Number(toAccountId) === accountId) {
        setFormError("Seleziona un conto di destinazione diverso dall'origine.");
        return;
      }
    }
    const parsed = parseAmountToCents(amountStr);
    if (parsed === null || parsed === 0) {
      setFormError("Inserisci un importo valido diverso da zero.");
      return;
    }
    if (!payee.trim()) {
      setFormError("Inserisci il beneficiario o la descrizione.");
      return;
    }
    if (!nextDueDate) {
      setFormError("Inserisci la prossima data di scadenza.");
      return;
    }

    const absCents = Math.abs(parsed);
    const signedCents = kind === "expense" ? -absCents : absCents;
    const destId = kind === "transfer" && toAccountId ? Number(toAccountId) : null;
    const catId = categoryId ? Number(categoryId) : null;

    setBusy(true);
    try {
      if (editingRule) {
        await moneyApi.updateRecurringRule({
          id: editingRule.id,
          account_id: accountId,
          to_account_id: destId,
          category_id: catId,
          amount_cents: signedCents,
          payee: payee.trim(),
          notes: notes.trim(),
          frequency,
          next_due_date: nextDueDate,
          is_active: isActive,
        });
        onDataChanged("Regola ricorrente aggiornata.");
      } else {
        await moneyApi.createRecurringRule({
          account_id: accountId,
          to_account_id: destId,
          category_id: catId,
          amount_cents: signedCents,
          payee: payee.trim(),
          notes: notes.trim() || null,
          frequency,
          next_due_date: nextDueDate,
          is_active: isActive,
        });
        onDataChanged("Regola ricorrente creata.");
      }
      setModalOpen(false);
    } catch (err) {
      setFormError(extractErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleExecute = async (r: RecurringRule) => {
    setExecutingId(r.id);
    try {
      const res = await moneyApi.executeRecurringRule(r.id);
      onDataChanged(
        `Scadenza "${res.updated_rule.payee}" registrata. Prossima scadenza: ${formatDateIt(
          res.updated_rule.next_due_date
        )}.`
      );
    } catch (err) {
      onError(extractErrorMessage(err));
    } finally {
      setExecutingId(null);
    }
  };

  const handleDelete = async (r: RecurringRule) => {
    if (!window.confirm(`Eliminare la scadenza ricorrente "${r.payee}"?`)) {
      return;
    }
    try {
      await moneyApi.deleteRecurringRule(r.id);
      onDataChanged("Scadenza ricorrente eliminata.");
    } catch (err) {
      onError(extractErrorMessage(err));
    }
  };

  return (
    <div className="stack-md">
      <div className="card">
        <div className="card-header">
          <span className="card-title">
            <CalendarClock size={16} />
            Scadenzario Ricorrenze ({rules.length})
          </span>
          <button type="button" className="btn btn-primary" onClick={openCreate}>
            <Plus size={15} />
            Nuova Scadenza
          </button>
        </div>

        <div className="table-wrap">
          {loading && rules.length === 0 ? (
            <div className="empty-state">Caricamento scadenzario...</div>
          ) : rules.length === 0 ? (
            <div className="empty-state">
              Nessuna regola ricorrente configurata. Aggiungi bollette, stipendi o affitti.
            </div>
          ) : (
            <table className="ledger-table">
              <thead>
                <tr>
                  <th>Prossima Scadenza</th>
                  <th>Beneficiario</th>
                  <th>Conto</th>
                  <th>Categoria</th>
                  <th>Frequenza</th>
                  <th className="right">Importo</th>
                  <th className="right">Azioni</th>
                </tr>
              </thead>
              <tbody>
                {rules.map((r) => {
                  const upc = upcomingMap.get(r.id);
                  const acc = accountMap.get(r.account_id);
                  const toAcc =
                    r.to_account_id != null
                      ? accountMap.get(r.to_account_id)
                      : undefined;
                  const cat =
                    r.category_id != null
                      ? categoryMap.get(r.category_id)
                      : undefined;
                  return (
                    <tr
                      key={r.id}
                      style={{ opacity: r.is_active ? 1 : 0.55 }}
                    >
                      <td style={{ whiteSpace: "nowrap" }}>
                        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                          <span className="num">{formatDateIt(r.next_due_date)}</span>
                          {r.is_active && upc?.is_overdue && (
                            <span className="badge badge-overdue">
                              <AlertTriangle size={11} />
                              Scaduta
                            </span>
                          )}
                          {r.is_active && upc && !upc.is_overdue && (
                            <span className="badge badge-upcoming">
                              Tra {upc.days_until_due} gg
                            </span>
                          )}
                          {!r.is_active && (
                            <span className="badge badge-neutral">Sospesa</span>
                          )}
                        </div>
                      </td>
                      <td>
                        <strong>{r.payee}</strong>
                        {r.notes && (
                          <div style={{ fontSize: 12, color: "var(--text-muted)" }}>
                            {r.notes}
                          </div>
                        )}
                      </td>
                      <td>
                        {acc?.name ?? `#${r.account_id}`}
                        {toAcc ? ` → ${toAcc.name}` : ""}
                      </td>
                      <td>
                        {cat ? (
                          <span className="badge badge-neutral">{cat.name}</span>
                        ) : (
                          <span className="text-muted">—</span>
                        )}
                      </td>
                      <td>{FREQUENCY_LABELS[r.frequency]}</td>
                      <td
                        className={`right num ${
                          r.to_account_id != null
                            ? "text-secondary"
                            : r.amount_cents >= 0
                            ? "text-income"
                            : "text-expense"
                        }`}
                        style={{ fontWeight: 700 }}
                      >
                        {formatCurrency(r.amount_cents, acc?.currency ?? "EUR")}
                      </td>
                      <td className="right">
                        <div style={{ display: "inline-flex", gap: 6, alignItems: "center" }}>
                          <button
                            type="button"
                            className="btn btn-primary btn-sm"
                            disabled={!r.is_active || executingId === r.id}
                            onClick={() => handleExecute(r)}
                          >
                            <Play size={12} />
                            {executingId === r.id ? "..." : "Registra ora"}
                          </button>
                          <button
                            type="button"
                            className="btn-icon"
                            title="Modifica"
                            onClick={() => openEdit(r)}
                          >
                            <Edit2 size={14} />
                          </button>
                          <button
                            type="button"
                            className="btn-icon danger"
                            title="Elimina"
                            onClick={() => handleDelete(r)}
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
              <h3>{editingRule ? "Modifica Scadenza" : "Nuova Scadenza Ricorrente"}</h3>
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

                <div style={{ display: "flex", gap: 8 }}>
                  <button
                    type="button"
                    className={`btn ${kind === "expense" ? "btn-danger" : ""}`}
                    style={{ flex: 1 }}
                    onClick={() => setKind("expense")}
                  >
                    Uscita
                  </button>
                  <button
                    type="button"
                    className={`btn ${kind === "income" ? "btn-primary" : ""}`}
                    style={{ flex: 1 }}
                    onClick={() => setKind("income")}
                  >
                    Entrata
                  </button>
                  <button
                    type="button"
                    className={`btn ${kind === "transfer" ? "btn-secondary" : ""}`}
                    style={{ flex: 1 }}
                    onClick={() => setKind("transfer")}
                  >
                    Giroconto
                  </button>
                </div>

                <div className="form-grid-2">
                  <div className="field">
                    <label htmlFor="rec-acc">
                      {kind === "transfer" ? "Da Conto" : "Conto"}
                    </label>
                    <select
                      id="rec-acc"
                      className="select"
                      value={accountId}
                      onChange={(e) => setAccountId(Number(e.target.value))}
                    >
                      {accounts.map((a) => (
                        <option key={a.id} value={a.id}>
                          {a.name}
                        </option>
                      ))}
                    </select>
                  </div>

                  {kind === "transfer" ? (
                    <div className="field">
                      <label htmlFor="rec-to-acc">A Conto</label>
                      <select
                        id="rec-to-acc"
                        className="select"
                        value={toAccountId}
                        onChange={(e) => setToAccountId(e.target.value)}
                      >
                        <option value="">Seleziona...</option>
                        {accounts.map((a) => (
                          <option key={a.id} value={a.id}>
                            {a.name}
                          </option>
                        ))}
                      </select>
                    </div>
                  ) : (
                    <div className="field">
                      <label htmlFor="rec-cat">Categoria</label>
                      <select
                        id="rec-cat"
                        className="select"
                        value={categoryId}
                        onChange={(e) => setCategoryId(e.target.value)}
                      >
                        <option value="">— Senza categoria —</option>
                        {categories
                          .filter((c) => c.kind === kind)
                          .map((c) => (
                            <option key={c.id} value={c.id}>
                              {c.name}
                            </option>
                          ))}
                      </select>
                    </div>
                  )}
                </div>

                <div className="form-grid-3">
                  <div className="field">
                    <label htmlFor="rec-amount">Importo</label>
                    <input
                      id="rec-amount"
                      className="input num"
                      type="text"
                      value={amountStr}
                      onChange={(e) => setAmountStr(e.target.value)}
                      placeholder="0,00"
                    />
                  </div>
                  <div className="field">
                    <label htmlFor="rec-freq">Frequenza</label>
                    <select
                      id="rec-freq"
                      className="select"
                      value={frequency}
                      onChange={(e) =>
                        setFrequency(e.target.value as RecurringFrequency)
                      }
                    >
                      {(Object.keys(FREQUENCY_LABELS) as RecurringFrequency[]).map(
                        (f) => (
                          <option key={f} value={f}>
                            {FREQUENCY_LABELS[f]}
                          </option>
                        )
                      )}
                    </select>
                  </div>
                  <div className="field">
                    <label htmlFor="rec-date">Prossima Scadenza</label>
                    <input
                      id="rec-date"
                      className="input"
                      type="date"
                      value={nextDueDate}
                      onChange={(e) => setNextDueDate(e.target.value)}
                    />
                  </div>
                </div>

                <div className="field">
                  <label htmlFor="rec-payee">Beneficiario / Descrizione</label>
                  <input
                    id="rec-payee"
                    className="input"
                    type="text"
                    value={payee}
                    onChange={(e) => setPayee(e.target.value)}
                    placeholder="Es. Affitto, Stipendio, Abbonamento Fibra..."
                  />
                </div>

                <div className="field">
                  <label htmlFor="rec-notes">Note</label>
                  <input
                    id="rec-notes"
                    className="input"
                    type="text"
                    value={notes}
                    onChange={(e) => setNotes(e.target.value)}
                  />
                </div>

                <label
                  style={{
                    display: "flex",
                    alignItems: "center",
                    gap: 8,
                    fontSize: 13,
                    cursor: "pointer",
                  }}
                >
                  <input
                    type="checkbox"
                    checked={isActive}
                    onChange={(e) => setIsActive(e.target.checked)}
                  />
                  Regola attiva
                </label>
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
                  {busy ? "Salvataggio..." : editingRule ? "Salva" : "Crea Scadenza"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}
    </div>
  );
}
