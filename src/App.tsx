import { useCallback, useEffect, useRef, useState } from "react";
import {
  ArrowLeftRight,
  BarChart3,
  BookOpen,
  CalendarClock,
  Clock,
  Landmark,
  LayoutDashboard,
  Lock,
  PieChart,
  Plus,
  ShieldCheck,
  Wrench,
} from "lucide-react";
import renarIcon from "./assets/renar-icon.png";
import aqprojectLogoDark from "./assets/aqproject-logo-dark.png";
import {
  Account,
  Category,
  moneyApi,
  Transaction,
  VaultStatus,
} from "./types/money";
import { extractErrorMessage } from "./utils/format";
import { VaultScreen } from "./components/VaultScreen";
import { DashboardView } from "./components/DashboardView";
import { AccountsView } from "./components/AccountsView";
import { LedgerView } from "./components/LedgerView";
import { RecurringView } from "./components/RecurringView";
import { BudgetsCategoriesView } from "./components/BudgetsCategoriesView";
import { ReportsView } from "./components/ReportsView";
import { ToolsView } from "./components/ToolsView";
import { TransactionModal, TransferModal } from "./components/Modals";

type SectionId =
  | "dashboard"
  | "accounts"
  | "ledger"
  | "recurring"
  | "budgets"
  | "reports"
  | "tools";

interface ToastItem {
  id: number;
  kind: "success" | "error";
  text: string;
}

const AUTO_LOCK_SECONDS = 15 * 60;

const NAV_ITEMS: { id: SectionId; label: string; icon: typeof LayoutDashboard }[] =
  [
    { id: "dashboard", label: "Riepilogo", icon: LayoutDashboard },
    { id: "accounts", label: "Conti", icon: Landmark },
    { id: "ledger", label: "Registro Movimenti", icon: BookOpen },
    { id: "recurring", label: "Scadenzario", icon: CalendarClock },
    { id: "budgets", label: "Budget & Categorie", icon: PieChart },
    { id: "reports", label: "Report & Grafici", icon: BarChart3 },
    { id: "tools", label: "Strumenti & Backup", icon: Wrench },
  ];

function basename(path: string | null | undefined): string {
  if (!path) return "Vault aperto";
  const parts = path.split(/[/\\]/);
  return parts[parts.length - 1] || path;
}

function formatRemainingMinutes(minutes: number): string {
  if (minutes <= 0) return "< 1 min";
  return `${minutes} min`;
}

export function App() {
  const [vaultStatus, setVaultStatus] = useState<VaultStatus | null>(null);
  const [checkingVault, setCheckingVault] = useState(true);

  const [section, setSection] = useState<SectionId>("dashboard");
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [categories, setCategories] = useState<Category[]>([]);
  const [refreshToken, setRefreshToken] = useState(0);

  const [ledgerAccountId, setLedgerAccountId] = useState<number | null>(null);
  const [txModalOpen, setTxModalOpen] = useState(false);
  const [editingTx, setEditingTx] = useState<Transaction | null>(null);
  const [txDefaultAccountId, setTxDefaultAccountId] = useState<number | null>(
    null
  );
  const [transferModalOpen, setTransferModalOpen] = useState(false);

  const [minutesLeft, setMinutesLeft] = useState(Math.ceil(AUTO_LOCK_SECONDS / 60));
  const lastActivityRef = useRef<number>(Date.now());
  const lockingRef = useRef<boolean>(false);
  const [toasts, setToasts] = useState<ToastItem[]>([]);

  const pushToast = useCallback((kind: "success" | "error", text: string) => {
    const id = Date.now() + Math.floor(Math.random() * 1000);
    setToasts((prev) => [...prev, { id, kind, text }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 4500);
  }, []);

  const handleError = useCallback(
    (msg: string) => {
      pushToast("error", msg);
    },
    [pushToast]
  );

  const handleDataChanged = useCallback(
    (msg?: string) => {
      setRefreshToken((t) => t + 1);
      if (msg) pushToast("success", msg);
    },
    [pushToast]
  );

  // Initial vault status check
  useEffect(() => {
    moneyApi
      .vaultStatus()
      .then((st) => setVaultStatus(st))
      .catch(() => setVaultStatus({ is_unlocked: false, vault_path: null }))
      .finally(() => setCheckingVault(false));
  }, []);

  // Load shared accounts & categories when unlocked
  useEffect(() => {
    if (!vaultStatus?.is_unlocked) return;
    let cancelled = false;
    Promise.all([moneyApi.listAccounts(true), moneyApi.listCategories()])
      .then(([accs, cats]) => {
        if (cancelled) return;
        setAccounts(accs);
        setCategories(cats);
      })
      .catch((err) => {
        if (!cancelled) handleError(extractErrorMessage(err));
      });
    return () => {
      cancelled = true;
    };
  }, [vaultStatus?.is_unlocked, refreshToken, handleError]);

  const handleLockVault = useCallback(async () => {
    try {
      const st = await moneyApi.lockVault();
      setVaultStatus(st);
      setAccounts([]);
      setCategories([]);
      setTxModalOpen(false);
      setTransferModalOpen(false);
    } catch (err) {
      handleError(extractErrorMessage(err));
    }
  }, [handleError]);

  // 15-minute inactivity auto-lock (re-renders only when displayed minute changes; no async side effects in setState)
  useEffect(() => {
    if (!vaultStatus?.is_unlocked) return;
    lastActivityRef.current = Date.now();
    lockingRef.current = false;
    setMinutesLeft(Math.ceil(AUTO_LOCK_SECONDS / 60));

    const resetTimer = () => {
      const now = Date.now();
      if (now - lastActivityRef.current < 1000) return;
      lastActivityRef.current = now;
      const fullMinutes = Math.ceil(AUTO_LOCK_SECONDS / 60);
      setMinutesLeft((prev) => (prev === fullMinutes ? prev : fullMinutes));
    };
    const events: (keyof WindowEventMap)[] = [
      "mousemove",
      "keydown",
      "mousedown",
      "scroll",
      "touchstart",
    ];
    events.forEach((ev) => window.addEventListener(ev, resetTimer, { passive: true }));

    const interval = window.setInterval(() => {
      const elapsedSec = Math.floor((Date.now() - lastActivityRef.current) / 1000);
      const remainingSec = Math.max(0, AUTO_LOCK_SECONDS - elapsedSec);
      if (remainingSec <= 0) {
        if (!lockingRef.current) {
          lockingRef.current = true;
          window.clearInterval(interval);
          setMinutesLeft(0);
          void handleLockVault();
        }
        return;
      }
      const nextMinutes = Math.ceil(remainingSec / 60);
      setMinutesLeft((prev) => (prev === nextMinutes ? prev : nextMinutes));
    }, 1000);

    return () => {
      events.forEach((ev) => window.removeEventListener(ev, resetTimer));
      window.clearInterval(interval);
    };
  }, [vaultStatus?.is_unlocked, handleLockVault]);

  if (checkingVault) {
    return (
      <div className="vault-screen">
        <div style={{ color: "#ffffff", fontSize: 15, fontWeight: 600 }}>
          Inizializzazione Renar...
        </div>
      </div>
    );
  }

  if (!vaultStatus?.is_unlocked) {
    return (
      <VaultScreen
        onUnlocked={(status) => {
          setVaultStatus(status);
          setSection("dashboard");
          setRefreshToken((t) => t + 1);
        }}
      />
    );
  }

  const currentNav = NAV_ITEMS.find((n) => n.id === section) ?? NAV_ITEMS[0];

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="sidebar-brand">
          <img
            src={renarIcon}
            alt="Renar"
            style={{ width: 34, height: 34, borderRadius: 8, flexShrink: 0 }}
          />
          <div>
            <h1>Renar</h1>
            <span>Finanze Personali</span>
          </div>
        </div>

        <nav className="sidebar-nav">
          {NAV_ITEMS.map((item) => {
            const Icon = item.icon;
            return (
              <button
                key={item.id}
                type="button"
                className={`nav-item ${section === item.id ? "active" : ""}`}
                onClick={() => setSection(item.id)}
              >
                <Icon size={16} />
                <span>{item.label}</span>
              </button>
            );
          })}
        </nav>

        <div className="sidebar-footer" style={{ flexDirection: "column", alignItems: "flex-start", gap: 6 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
            <ShieldCheck size={14} />
            <span>100% Offline • Cifratura Locale</span>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8, width: "100%", justifyContent: "space-between", opacity: 0.85 }}>
            <span style={{ fontSize: 11 }}>Renar • © 2026 aqproject</span>
            <img
              src={aqprojectLogoDark}
              alt="aqproject"
              style={{ height: 18, width: "auto" }}
            />
          </div>
        </div>
      </aside>

      <div className="main-area">
        <header className="topbar">
          <div className="topbar-left">
            <h2 className="topbar-title">{currentNav.label}</h2>
            <span className="vault-pill" title={vaultStatus.vault_path ?? ""}>
              <Lock size={12} />
              {basename(vaultStatus.vault_path)}
            </span>
          </div>

          <div className="topbar-actions">
            <span
              className="autolock-badge num"
              title="Blocco automatico per inattività (15 min)"
            >
              <Clock size={13} />
              {formatRemainingMinutes(minutesLeft)}
            </span>
            <button
              type="button"
              className="btn"
              onClick={handleLockVault}
              title="Blocca subito il vault"
            >
              <Lock size={14} />
              Blocca subito
            </button>
            <button
              type="button"
              className="btn btn-secondary"
              onClick={() => setTransferModalOpen(true)}
            >
              <ArrowLeftRight size={14} />
              Giroconto
            </button>
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => {
                setEditingTx(null);
                setTxDefaultAccountId(ledgerAccountId);
                setTxModalOpen(true);
              }}
            >
              <Plus size={14} />
              Nuovo Movimento
            </button>
          </div>
        </header>

        <main className="content-scroll">
          {section === "dashboard" && (
            <DashboardView
              refreshToken={refreshToken}
              onOpenAccountLedger={(accId) => {
                setLedgerAccountId(accId);
                setSection("ledger");
              }}
              onNavigateSection={(sec) => setSection(sec)}
              onDataChanged={handleDataChanged}
              onError={handleError}
            />
          )}

          {section === "accounts" && (
            <AccountsView
              refreshToken={refreshToken}
              onOpenAccountLedger={(accId) => {
                setLedgerAccountId(accId);
                setSection("ledger");
              }}
              onDataChanged={handleDataChanged}
              onError={handleError}
            />
          )}

          {section === "ledger" && (
            <LedgerView
              accounts={accounts}
              categories={categories}
              refreshToken={refreshToken}
              selectedAccountId={ledgerAccountId}
              onSelectAccountId={setLedgerAccountId}
              onNewTransaction={(accId) => {
                setEditingTx(null);
                setTxDefaultAccountId(accId ?? null);
                setTxModalOpen(true);
              }}
              onEditTransaction={(tx) => {
                setEditingTx(tx);
                setTxModalOpen(true);
              }}
              onNewTransfer={() => setTransferModalOpen(true)}
              onDataChanged={handleDataChanged}
              onError={handleError}
            />
          )}

          {section === "recurring" && (
            <RecurringView
              accounts={accounts}
              categories={categories}
              refreshToken={refreshToken}
              onDataChanged={handleDataChanged}
              onError={handleError}
            />
          )}

          {section === "budgets" && (
            <BudgetsCategoriesView
              accounts={accounts}
              categories={categories}
              refreshToken={refreshToken}
              onDataChanged={handleDataChanged}
              onError={handleError}
            />
          )}

          {section === "reports" && (
            <ReportsView
              accounts={accounts}
              refreshToken={refreshToken}
              onError={handleError}
            />
          )}

          {section === "tools" && (
            <ToolsView
              accounts={accounts}
              onDataChanged={handleDataChanged}
              onVaultRestored={(status) => {
                setVaultStatus(status);
                setSection("dashboard");
                handleDataChanged("Backup ripristinato e vault sbloccato.");
              }}
              onError={handleError}
            />
          )}
        </main>
      </div>

      {txModalOpen && (
        <TransactionModal
          accounts={accounts}
          categories={categories}
          initialTransaction={editingTx}
          defaultAccountId={txDefaultAccountId}
          onClose={() => setTxModalOpen(false)}
          onSaved={(msg) => {
            setTxModalOpen(false);
            handleDataChanged(msg);
          }}
        />
      )}

      {transferModalOpen && (
        <TransferModal
          accounts={accounts}
          categories={categories}
          onClose={() => setTransferModalOpen(false)}
          onSaved={(msg) => {
            setTransferModalOpen(false);
            handleDataChanged(msg);
          }}
        />
      )}

      {toasts.length > 0 && (
        <div className="toast-container">
          {toasts.map((t) => (
            <div key={t.id} className={`toast ${t.kind}`}>
              {t.text}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

export default App;
