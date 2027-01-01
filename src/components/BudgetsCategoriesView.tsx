import { FormEvent, useEffect, useMemo, useState } from "react";
import { Edit2, PieChart, Plus, Tag, Trash2, Check, X } from "lucide-react";
import {
  Account,
  BudgetStatusItem,
  Category,
  CategoryKind,
  moneyApi,
} from "../types/money";
import {
  CATEGORY_KIND_LABELS,
  currentMonthIso,
  extractErrorMessage,
  formatCurrency,
  formatMonthIt,
  parseAmountToCents,
} from "../utils/format";
import { getActiveCurrencies } from "../utils/ledger";

interface BudgetsCategoriesViewProps {
  accounts: Account[];
  categories: Category[];
  refreshToken: number;
  onDataChanged: (msg?: string) => void;
  onError: (msg: string) => void;
}

export function BudgetsCategoriesView({
  accounts,
  categories,
  refreshToken,
  onDataChanged,
  onError,
}: BudgetsCategoriesViewProps) {
  const [subTab, setSubTab] = useState<"budgets" | "categories">("budgets");

  const availableCurrencies = useMemo(
    () => getActiveCurrencies(accounts),
    [accounts]
  );
  const [selectedCurrency, setSelectedCurrency] = useState<string>(
    availableCurrencies[0] ?? "EUR"
  );

  useEffect(() => {
    if (!availableCurrencies.includes(selectedCurrency)) {
      setSelectedCurrency(availableCurrencies[0] ?? "EUR");
    }
  }, [availableCurrencies, selectedCurrency]);

  // Budgets state
  const [selectedMonth, setSelectedMonth] = useState(currentMonthIso());
  const [budgetStatus, setBudgetStatus] = useState<BudgetStatusItem[]>([]);
  const [loadingBudgets, setLoadingBudgets] = useState(true);

  const expenseCategories = categories.filter((c) => c.kind === "expense");
  const [budgetCatId, setBudgetCatId] = useState<number>(
    expenseCategories[0]?.id ?? 0
  );
  const [budgetScope, setBudgetScope] = useState<"month" | "*">("*");
  const [budgetLimitStr, setBudgetLimitStr] = useState("");
  const [savingBudget, setSavingBudget] = useState(false);

  // Categories state
  const [newCatName, setNewCatName] = useState("");
  const [newCatKind, setNewCatKind] = useState<CategoryKind>("expense");
  const [savingCat, setSavingCat] = useState(false);
  const [editingCatId, setEditingCatId] = useState<number | null>(null);
  const [editingCatName, setEditingCatName] = useState("");
  const [editingCatKind, setEditingCatKind] = useState<CategoryKind>("expense");

  useEffect(() => {
    if (!budgetCatId && expenseCategories.length > 0) {
      setBudgetCatId(expenseCategories[0].id);
    }
  }, [budgetCatId, expenseCategories]);

  useEffect(() => {
    let cancelled = false;
    const load = async () => {
      setLoadingBudgets(true);
      try {
        const items = await moneyApi.getBudgetStatus(selectedMonth, selectedCurrency);
        if (!cancelled) setBudgetStatus(items);
      } catch (err) {
        if (!cancelled) onError(extractErrorMessage(err));
      } finally {
        if (!cancelled) setLoadingBudgets(false);
      }
    };
    load();
    return () => {
      cancelled = true;
    };
  }, [selectedMonth, selectedCurrency, refreshToken, onError]);

  const handleUpsertBudget = async (e: FormEvent) => {
    e.preventDefault();
    if (!budgetCatId) {
      onError("Seleziona una categoria di spesa.");
      return;
    }
    const parsed = parseAmountToCents(budgetLimitStr);
    if (parsed === null || parsed <= 0) {
      onError("Inserisci un limite di budget valido (> 0).");
      return;
    }

    setSavingBudget(true);
    try {
      await moneyApi.upsertBudget({
        category_id: budgetCatId,
        month: budgetScope === "*" ? "*" : selectedMonth,
        limit_cents: parsed,
      });
      setBudgetLimitStr("");
      onDataChanged("Budget salvato.");
    } catch (err) {
      onError(extractErrorMessage(err));
    } finally {
      setSavingBudget(false);
    }
  };

  const handleDeleteBudget = async (b: BudgetStatusItem) => {
    if (
      !window.confirm(
        `Eliminare il budget per "${b.category_name}" (${formatMonthIt(b.month)})?`
      )
    ) {
      return;
    }
    try {
      await moneyApi.deleteBudget(b.budget_id);
      onDataChanged("Budget eliminato.");
    } catch (err) {
      onError(extractErrorMessage(err));
    }
  };

  const handleCreateCategory = async (e: FormEvent) => {
    e.preventDefault();
    if (!newCatName.trim()) {
      onError("Inserisci il nome della categoria.");
      return;
    }
    setSavingCat(true);
    try {
      await moneyApi.createCategory({
        name: newCatName.trim(),
        kind: newCatKind,
        parent_id: null,
      });
      setNewCatName("");
      onDataChanged("Categoria creata.");
    } catch (err) {
      onError(extractErrorMessage(err));
    } finally {
      setSavingCat(false);
    }
  };

  const startEditCategory = (cat: Category) => {
    setEditingCatId(cat.id);
    setEditingCatName(cat.name);
    setEditingCatKind(cat.kind);
  };

  const saveEditCategory = async (cat: Category) => {
    if (!editingCatName.trim()) return;
    try {
      await moneyApi.updateCategory({
        id: cat.id,
        name: editingCatName.trim(),
        parent_id: cat.parent_id,
        kind: editingCatKind,
      });
      setEditingCatId(null);
      onDataChanged("Categoria aggiornata.");
    } catch (err) {
      onError(extractErrorMessage(err));
    }
  };

  const handleDeleteCategory = async (cat: Category) => {
    if (!window.confirm(`Eliminare la categoria "${cat.name}"?`)) {
      return;
    }
    try {
      await moneyApi.deleteCategory(cat.id);
      onDataChanged("Categoria eliminata.");
    } catch (err) {
      onError(extractErrorMessage(err));
    }
  };

  return (
    <div className="stack-md">
      <div className="tabs">
        <button
          type="button"
          className={`tab-btn ${subTab === "budgets" ? "active" : ""}`}
          onClick={() => setSubTab("budgets")}
        >
          <PieChart size={14} style={{ marginRight: 6, verticalAlign: -2 }} />
          Budget Mensili
        </button>
        <button
          type="button"
          className={`tab-btn ${subTab === "categories" ? "active" : ""}`}
          onClick={() => setSubTab("categories")}
        >
          <Tag size={14} style={{ marginRight: 6, verticalAlign: -2 }} />
          Categorie ({categories.length})
        </button>
      </div>

      {subTab === "budgets" && (
        <div className="stack-md">
          <div className="card">
            <div className="card-header">
              <span className="card-title">Imposta / Aggiorna Budget</span>
              <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <label htmlFor="bdg-month" style={{ fontSize: 12, fontWeight: 600 }}>
                  Mese di riferimento:
                </label>
                <input
                  id="bdg-month"
                  className="input"
                  style={{ width: 155 }}
                  type="month"
                  value={selectedMonth}
                  onChange={(e) => setSelectedMonth(e.target.value)}
                />
              </div>
            </div>
            <div className="card-body">
              <form
                onSubmit={handleUpsertBudget}
                style={{
                  display: "flex",
                  flexWrap: "wrap",
                  gap: 10,
                  alignItems: "flex-end",
                }}
              >
                <div className="field" style={{ flex: 1, minWidth: 180 }}>
                  <label htmlFor="bdg-cat">Categoria (Uscita)</label>
                  <select
                    id="bdg-cat"
                    className="select"
                    value={budgetCatId}
                    onChange={(e) => setBudgetCatId(Number(e.target.value))}
                  >
                    {expenseCategories.map((c) => (
                      <option key={c.id} value={c.id}>
                        {c.name}
                      </option>
                    ))}
                  </select>
                </div>

                <div className="field" style={{ minWidth: 190 }}>
                  <label htmlFor="bdg-scope">Validità</label>
                  <select
                    id="bdg-scope"
                    className="select"
                    value={budgetScope}
                    onChange={(e) =>
                      setBudgetScope(e.target.value as "month" | "*")
                    }
                  >
                    <option value="*">Ricorrente ogni mese (*)</option>
                    <option value="month">Solo {selectedMonth}</option>
                  </select>
                </div>

                <div className="field" style={{ width: 150 }}>
                  <label htmlFor="bdg-limit">Limite Mensile</label>
                  <input
                    id="bdg-limit"
                    className="input num"
                    type="text"
                    value={budgetLimitStr}
                    onChange={(e) => setBudgetLimitStr(e.target.value)}
                    placeholder="Es. 400,00"
                  />
                </div>

                <button
                  type="submit"
                  className="btn btn-primary"
                  disabled={savingBudget || expenseCategories.length === 0}
                >
                  <Plus size={14} />
                  {savingBudget ? "Salvataggio..." : "Salva Budget"}
                </button>
              </form>
            </div>
          </div>

          <div className="card">
            <div className="card-header">
              <span className="card-title">
                Stato Budget — {formatMonthIt(selectedMonth)} ({selectedCurrency})
              </span>
              {availableCurrencies.length > 1 && (
                <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                  <span className="text-secondary" style={{ fontSize: 12 }}>
                    Valuta spesa:
                  </span>
                  <select
                    className="select"
                    style={{ width: 95 }}
                    value={selectedCurrency}
                    onChange={(e) => setSelectedCurrency(e.target.value)}
                    aria-label="Valuta spesa budget"
                  >
                    {availableCurrencies.map((cur) => (
                      <option key={cur} value={cur}>
                        {cur}
                      </option>
                    ))}
                  </select>
                </div>
              )}
            </div>
            <div className="card-body">
              {loadingBudgets && budgetStatus.length === 0 ? (
                <div className="empty-state">Caricamento budget...</div>
              ) : budgetStatus.length === 0 ? (
                <div className="empty-state">
                  Nessun budget configurato per {selectedMonth}.
                </div>
              ) : (
                <div className="stack-sm">
                  {budgetStatus.map((b) => {
                    const pct = Math.max(0, b.percent_used);
                    const colorClass =
                      pct > 100
                        ? "progress-red"
                        : pct >= 80
                        ? "progress-yellow"
                        : "progress-green";
                    return (
                      <div
                        key={b.budget_id}
                        style={{
                          padding: "12px 14px",
                          border: "1px solid var(--border)",
                          borderRadius: "var(--radius-sm)",
                          background: "var(--bg-subtle)",
                        }}
                      >
                        <div
                          style={{
                            display: "flex",
                            justifyContent: "space-between",
                            alignItems: "center",
                            marginBottom: 8,
                            gap: 10,
                          }}
                        >
                          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                            <strong>{b.category_name}</strong>
                            <span className="badge badge-neutral">
                              {formatMonthIt(b.month)}
                            </span>
                          </div>
                          <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
                            <span className="num" style={{ fontSize: 13 }}>
                              Speso:{" "}
                              <strong>
                                {formatCurrency(b.spent_cents, selectedCurrency)}
                              </strong>{" "}
                              / {formatCurrency(b.limit_cents, selectedCurrency)}{" "}
                              <span
                                className={
                                  b.remaining_cents >= 0
                                    ? "text-income"
                                    : "text-expense"
                                }
                                style={{ fontWeight: 600 }}
                              >
                                ({b.remaining_cents >= 0 ? "Residuo " : "Sforato "}
                                {formatCurrency(
                                  Math.abs(b.remaining_cents),
                                  selectedCurrency
                                )}
                                )
                              </span>
                            </span>
                            <button
                              type="button"
                              className="btn-icon danger"
                              title="Elimina budget"
                              onClick={() => handleDeleteBudget(b)}
                            >
                              <Trash2 size={14} />
                            </button>
                          </div>
                        </div>
                        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                          <div className="progress-track" style={{ flex: 1 }}>
                            <div
                              className={`progress-fill ${colorClass}`}
                              style={{ width: `${Math.min(pct, 100)}%` }}
                            />
                          </div>
                          <span
                            className="num"
                            style={{
                              width: 52,
                              textAlign: "right",
                              fontSize: 12,
                              fontWeight: 700,
                              color:
                                pct > 100
                                  ? "var(--expense)"
                                  : pct >= 80
                                  ? "var(--warning)"
                                  : "var(--income)",
                            }}
                          >
                            {pct.toFixed(1)}%
                          </span>
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        </div>
      )}

      {subTab === "categories" && (
        <div className="stack-md">
          <div className="card">
            <div className="card-header">
              <span className="card-title">Nuova Categoria</span>
            </div>
            <div className="card-body">
              <form
                onSubmit={handleCreateCategory}
                style={{
                  display: "flex",
                  flexWrap: "wrap",
                  gap: 10,
                  alignItems: "flex-end",
                }}
              >
                <div className="field" style={{ flex: 1, minWidth: 220 }}>
                  <label htmlFor="cat-name">Nome Categoria</label>
                  <input
                    id="cat-name"
                    className="input"
                    type="text"
                    value={newCatName}
                    onChange={(e) => setNewCatName(e.target.value)}
                    placeholder="Es. Alimentari, Stipendio, Utenze..."
                  />
                </div>
                <div className="field" style={{ minWidth: 160 }}>
                  <label htmlFor="cat-kind">Tipo</label>
                  <select
                    id="cat-kind"
                    className="select"
                    value={newCatKind}
                    onChange={(e) => setNewCatKind(e.target.value as CategoryKind)}
                  >
                    <option value="expense">Uscita</option>
                    <option value="income">Entrata</option>
                    <option value="transfer">Giroconto</option>
                  </select>
                </div>
                <button type="submit" className="btn btn-primary" disabled={savingCat}>
                  <Plus size={14} />
                  Aggiungi Categoria
                </button>
              </form>
            </div>
          </div>

          <div className="card">
            <div className="card-header">
              <span className="card-title">Elenco Categorie</span>
            </div>
            <div className="table-wrap">
              {categories.length === 0 ? (
                <div className="empty-state">Nessuna categoria disponibile.</div>
              ) : (
                <table className="ledger-table">
                  <thead>
                    <tr>
                      <th>Nome</th>
                      <th>Tipo</th>
                      <th className="right">Azioni</th>
                    </tr>
                  </thead>
                  <tbody>
                    {categories.map((cat) => {
                      const isEditing = editingCatId === cat.id;
                      return (
                        <tr key={cat.id}>
                          <td>
                            {isEditing ? (
                              <input
                                className="input"
                                value={editingCatName}
                                onChange={(e) => setEditingCatName(e.target.value)}
                              />
                            ) : (
                              <strong>{cat.name}</strong>
                            )}
                          </td>
                          <td>
                            {isEditing ? (
                              <select
                                className="select"
                                value={editingCatKind}
                                onChange={(e) =>
                                  setEditingCatKind(e.target.value as CategoryKind)
                                }
                              >
                                <option value="expense">Uscita</option>
                                <option value="income">Entrata</option>
                                <option value="transfer">Giroconto</option>
                              </select>
                            ) : (
                              <span
                                className={`badge ${
                                  cat.kind === "income"
                                    ? "badge-reconciled"
                                    : cat.kind === "expense"
                                    ? "badge-overdue"
                                    : "badge-neutral"
                                }`}
                              >
                                {CATEGORY_KIND_LABELS[cat.kind]}
                              </span>
                            )}
                          </td>
                          <td className="right">
                            {isEditing ? (
                              <div style={{ display: "inline-flex", gap: 4 }}>
                                <button
                                  type="button"
                                  className="btn-icon"
                                  title="Salva"
                                  onClick={() => saveEditCategory(cat)}
                                >
                                  <Check size={14} />
                                </button>
                                <button
                                  type="button"
                                  className="btn-icon"
                                  title="Annulla"
                                  onClick={() => setEditingCatId(null)}
                                >
                                  <X size={14} />
                                </button>
                              </div>
                            ) : (
                              <div style={{ display: "inline-flex", gap: 4 }}>
                                <button
                                  type="button"
                                  className="btn-icon"
                                  title="Rinomina"
                                  onClick={() => startEditCategory(cat)}
                                >
                                  <Edit2 size={14} />
                                </button>
                                <button
                                  type="button"
                                  className="btn-icon danger"
                                  title="Elimina"
                                  onClick={() => handleDeleteCategory(cat)}
                                >
                                  <Trash2 size={14} />
                                </button>
                              </div>
                            )}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
