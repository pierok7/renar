import { invoke } from "@tauri-apps/api/core";
import { isTauriRuntime, previewInvoke } from "../utils/browserPreview";

function safeInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime()) {
    return previewInvoke<T>(cmd, args);
  }
  return invoke<T>(cmd, args);
}

// ============================================================================
// Domain Enums & Value Types (amounts always in integer cents)
// ============================================================================

export type AccountType =
  | "checking"
  | "savings"
  | "credit_card"
  | "cash"
  | "investment";

export type CategoryKind = "income" | "expense" | "transfer";

export type TransactionStatus = "unverified" | "verified" | "reconciled";

export type RecurringFrequency =
  | "weekly"
  | "monthly"
  | "bimonthly"
  | "quarterly"
  | "yearly";

// ============================================================================
// Vault & Crypto
// ============================================================================

export interface VaultStatus {
  is_unlocked: boolean;
  vault_path: string | null;
}

// ============================================================================
// Accounts
// ============================================================================

export interface Account {
  id: number;
  name: string;
  account_type: AccountType;
  currency: string;
  account_number: string;
  initial_balance_cents: number;
  is_archived: boolean;
  created_at: string;
}

export interface CreateAccountInput {
  name: string;
  account_type: AccountType;
  currency?: string | null;
  account_number?: string | null;
  initial_balance_cents: number;
}

export interface UpdateAccountInput {
  id: number;
  name: string;
  account_type: AccountType;
  currency: string;
  account_number?: string | null;
  initial_balance_cents: number;
  is_archived: boolean;
}

// ============================================================================
// Categories
// ============================================================================

export interface Category {
  id: number;
  name: string;
  parent_id: number | null;
  kind: CategoryKind;
}

export interface CreateCategoryInput {
  name: string;
  parent_id?: number | null;
  kind: CategoryKind;
}

export interface UpdateCategoryInput {
  id: number;
  name: string;
  parent_id: number | null;
  kind: CategoryKind;
}

// ============================================================================
// Transactions & Transfers
// ============================================================================

export interface Transaction {
  id: number;
  account_id: number;
  category_id: number | null;
  amount_cents: number;
  date: string;
  payee: string;
  notes: string;
  status: TransactionStatus;
  transfer_peer_id: number | null;
  created_at: string;
}

export interface TransactionFilter {
  account_id?: number | null;
  category_id?: number | null;
  status?: TransactionStatus | null;
  start_date?: string | null;
  end_date?: string | null;
  search?: string | null;
  limit?: number | null;
  offset?: number | null;
}

export interface CreateTransactionInput {
  account_id: number;
  category_id?: number | null;
  amount_cents: number;
  date: string;
  payee: string;
  notes?: string | null;
  status?: TransactionStatus | null;
}

export interface CreateTransferInput {
  from_account_id: number;
  to_account_id: number;
  category_id?: number | null;
  amount_cents: number;
  date: string;
  payee: string;
  notes?: string | null;
  status?: TransactionStatus | null;
}

export interface TransferResult {
  outgoing: Transaction;
  incoming: Transaction;
}

export interface UpdateTransactionInput {
  id: number;
  account_id: number;
  category_id: number | null;
  amount_cents: number;
  date: string;
  payee: string;
  notes: string;
  status: TransactionStatus;
}

// ============================================================================
// Recurring Rules (Scadenzario)
// ============================================================================

export interface RecurringRule {
  id: number;
  account_id: number;
  to_account_id: number | null;
  category_id: number | null;
  amount_cents: number;
  payee: string;
  notes: string;
  frequency: RecurringFrequency;
  next_due_date: string;
  anchor_day: number;
  is_active: boolean;
}

export interface CreateRecurringRuleInput {
  account_id: number;
  to_account_id?: number | null;
  category_id?: number | null;
  amount_cents: number;
  payee: string;
  notes?: string | null;
  frequency: RecurringFrequency;
  next_due_date: string;
  anchor_day?: number | null;
  is_active?: boolean | null;
}

export interface UpdateRecurringRuleInput {
  id: number;
  account_id: number;
  to_account_id: number | null;
  category_id: number | null;
  amount_cents: number;
  payee: string;
  notes: string;
  frequency: RecurringFrequency;
  next_due_date: string;
  anchor_day?: number | null;
  is_active: boolean;
}

export interface UpcomingRecurringItem {
  rule: RecurringRule;
  is_overdue: boolean;
  days_until_due: number;
}

export interface ExecuteRecurringResult {
  created_transactions: Transaction[];
  updated_rule: RecurringRule;
}

// ============================================================================
// Budgets
// ============================================================================

export interface Budget {
  id: number;
  category_id: number;
  month: string;
  limit_cents: number;
}

export interface UpsertBudgetInput {
  category_id: number;
  month: string;
  limit_cents: number;
}

export interface BudgetStatusItem {
  budget_id: number;
  category_id: number;
  category_name: string;
  month: string;
  limit_cents: number;
  spent_cents: number;
  remaining_cents: number;
  percent_used: number;
}

// ============================================================================
// Reports
// ============================================================================

export interface AccountSummary {
  account: Account;
  current_balance_cents: number;
  reconciled_balance_cents: number;
  transaction_count: number;
}

export interface CurrencyTotal {
  currency: string;
  total_balance_cents: number;
  account_count: number;
}

export interface AccountsSummaryReport {
  accounts: AccountSummary[];
  totals_by_currency: CurrencyTotal[];
}

export interface MonthlyCashflowPoint {
  month: string;
  income_cents: number;
  expense_cents: number;
  net_cents: number;
}

export interface CategoryExpenseItem {
  category_id: number | null;
  category_name: string;
  total_cents: number;
  percentage: number;
}

export interface BalanceHistoryPoint {
  date: string;
  balance_cents: number;
}

// ============================================================================
// Backup, Restore, Export & Import
// ============================================================================

export interface BackupResult {
  path: string;
  sha256_hex: string;
  size_bytes: number;
  created_at: string;
}

export type ExportColumnKey =
  | "date"
  | "account"
  | "payee"
  | "category"
  | "status"
  | "amount"
  | "balance";

export interface ExportResult {
  path: string;
  rows_exported: number;
}

export interface ImportPreview {
  format: string;
  delimiter: string | null;
  sheets: string[];
  selected_sheet: string | null;
  headers: string[];
  sample_rows: string[][];
  total_rows: number;
  detected_period_start: string | null;
  detected_period_end: string | null;
  detected_period_kind: string | null;
  warnings: string[];
}

export interface ImportColumnMapping {
  date_col: number;
  payee_col: number;
  income_col: number | null;
  expense_col: number | null;
  notes_col: number | null;
  category_col: number | null;
}

export interface ImportRequest {
  file_path: string;
  account_id: number;
  delimiter: string | null;
  sheet_name: string | null;
  has_header: boolean;
  mapping: ImportColumnMapping;
  date_from: string | null;
  date_to: string | null;
  excluded_row_indices: number[] | null;
}

export interface ImportResult {
  imported_count: number;
  skipped_duplicates: number;
  skipped_out_of_period: number;
  skipped_empty: number;
  errors: string[];
}

// ============================================================================
// Typed Tauri IPC Client
// ============================================================================

export const moneyApi = {
  // App & Vault
  appInfo: () => safeInvoke<string>("app_info"),
  vaultStatus: () => safeInvoke<VaultStatus>("vault_status"),
  createVault: (path: string, password: string) =>
    safeInvoke<VaultStatus>("create_vault", { path, password }),
  unlockVault: (path: string, password: string) =>
    safeInvoke<VaultStatus>("unlock_vault", { path, password }),
  lockVault: () => safeInvoke<VaultStatus>("lock_vault"),
  changePassword: (currentPassword: string, newPassword: string) =>
    safeInvoke<void>("change_password", { currentPassword, newPassword }),

  // File Dialogs
  pickVaultFile: (mode: "open" | "create") =>
    safeInvoke<string | null>("pick_vault_file", { mode }),
  pickBackupFile: (mode: "open" | "save") =>
    safeInvoke<string | null>("pick_backup_file", { mode }),
  pickExportFile: (format: "xlsx" | "csv") =>
    safeInvoke<string | null>("pick_export_file", { format }),
  pickImportFile: () => safeInvoke<string | null>("pick_import_file"),

  // Accounts
  listAccounts: (includeArchived = false) =>
    safeInvoke<Account[]>("list_accounts", { includeArchived }),
  createAccount: (input: CreateAccountInput) =>
    safeInvoke<Account>("create_account", { input }),
  updateAccount: (input: UpdateAccountInput) =>
    safeInvoke<Account>("update_account", { input }),
  archiveAccount: (id: number, archived: boolean) =>
    safeInvoke<Account>("archive_account", { id, archived }),
  deleteAccount: (id: number) => safeInvoke<void>("delete_account", { id }),

  // Categories
  listCategories: () => safeInvoke<Category[]>("list_categories"),
  createCategory: (input: CreateCategoryInput) =>
    safeInvoke<Category>("create_category", { input }),
  updateCategory: (input: UpdateCategoryInput) =>
    safeInvoke<Category>("update_category", { input }),
  deleteCategory: (id: number) => safeInvoke<void>("delete_category", { id }),

  // Transactions & Transfers
  listTransactions: (filter?: TransactionFilter) =>
    safeInvoke<Transaction[]>("list_transactions", { filter: filter ?? null }),
  createTransaction: (input: CreateTransactionInput) =>
    safeInvoke<Transaction>("create_transaction", { input }),
  createTransfer: (input: CreateTransferInput) =>
    safeInvoke<TransferResult>("create_transfer", { input }),
  updateTransaction: (input: UpdateTransactionInput) =>
    safeInvoke<Transaction>("update_transaction", { input }),
  deleteTransaction: (id: number) =>
    safeInvoke<void>("delete_transaction", { id }),
  setTransactionStatus: (id: number, status: TransactionStatus) =>
    safeInvoke<Transaction>("set_transaction_status", { id, status }),

  // Recurring Rules
  listRecurringRules: () => safeInvoke<RecurringRule[]>("list_recurring_rules"),
  createRecurringRule: (input: CreateRecurringRuleInput) =>
    safeInvoke<RecurringRule>("create_recurring_rule", { input }),
  updateRecurringRule: (input: UpdateRecurringRuleInput) =>
    safeInvoke<RecurringRule>("update_recurring_rule", { input }),
  deleteRecurringRule: (id: number) =>
    safeInvoke<void>("delete_recurring_rule", { id }),
  getUpcomingRecurring: (daysAhead = 30) =>
    safeInvoke<UpcomingRecurringItem[]>("get_upcoming_recurring", { daysAhead }),
  executeRecurringRule: (id: number, overrideDate?: string | null) =>
    safeInvoke<ExecuteRecurringResult>("execute_recurring_rule", {
      id,
      overrideDate: overrideDate ?? null,
    }),

  // Budgets
  listBudgets: () => safeInvoke<Budget[]>("list_budgets"),
  upsertBudget: (input: UpsertBudgetInput) =>
    safeInvoke<Budget>("upsert_budget", { input }),
  deleteBudget: (id: number) => safeInvoke<void>("delete_budget", { id }),
  getBudgetStatus: (month: string, currency?: string | null) =>
    safeInvoke<BudgetStatusItem[]>("get_budget_status", {
      month,
      currency: currency ?? null,
    }),

  // Reports
  getAccountsSummary: () =>
    safeInvoke<AccountsSummaryReport>("get_accounts_summary"),
  getMonthlyCashflow: (months = 12, currency?: string | null) =>
    safeInvoke<MonthlyCashflowPoint[]>("get_monthly_cashflow", {
      months,
      currency: currency ?? null,
    }),
  getExpensesByCategory: (
    startDate: string,
    endDate: string,
    currency?: string | null
  ) =>
    safeInvoke<CategoryExpenseItem[]>("get_expenses_by_category", {
      startDate,
      endDate,
      currency: currency ?? null,
    }),
  getBalanceHistory: (
    accountId: number | null,
    startDate: string,
    endDate: string,
    currency?: string | null
  ) =>
    safeInvoke<BalanceHistoryPoint[]>("get_balance_history", {
      accountId,
      startDate,
      endDate,
      currency: currency ?? null,
    }),

  // Backup, Restore, Export & Import
  createBackup: (backupPath: string) =>
    safeInvoke<BackupResult>("create_backup", { backupPath }),
  restoreBackup: (
    backupPath: string,
    backupPassword: string,
    targetVaultPath?: string | null
  ) =>
    safeInvoke<VaultStatus>("restore_backup", {
      backupPath,
      backupPassword,
      targetVaultPath: targetVaultPath ?? null,
    }),
  exportXlsx: (
    outputPath: string,
    accountId?: number | null,
    columns?: ExportColumnKey[] | null
  ) =>
    safeInvoke<ExportResult>("export_xlsx", {
      outputPath,
      accountId: accountId ?? null,
      columns: columns ?? null,
    }),
  exportCsv: (
    outputPath: string,
    filter?: TransactionFilter | null,
    accountId?: number | null,
    columns?: ExportColumnKey[] | null
  ) =>
    safeInvoke<ExportResult>("export_csv", {
      outputPath,
      filter: filter ?? null,
      accountId: accountId ?? null,
      columns: columns ?? null,
    }),
  previewImport: (
    filePath: string,
    sheetName?: string | null,
    delimiter?: string | null
  ) =>
    safeInvoke<ImportPreview>("preview_import", {
      filePath,
      sheetName: sheetName ?? null,
      delimiter: delimiter ?? null,
    }),
  executeImport: (request: ImportRequest) =>
    safeInvoke<ImportResult>("execute_import", { request }),
};
