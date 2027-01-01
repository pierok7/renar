import { Account, VaultStatus } from "../types/money";
import { BackupRestoreSection } from "./tools/BackupRestoreSection";
import { CalculatorSection } from "./tools/CalculatorSection";
import { ExportImportSection } from "./tools/ExportImportSection";
import { PasswordSection } from "./tools/PasswordSection";
import { UpdatesInfoSection } from "./tools/UpdatesInfoSection";

interface ToolsViewProps {
  accounts: Account[];
  onDataChanged: (msg?: string) => void;
  onVaultRestored: (status: VaultStatus) => void;
  onError: (msg: string) => void;
}

export function ToolsView({
  accounts,
  onDataChanged,
  onVaultRestored,
  onError,
}: ToolsViewProps) {
  return (
    <div className="stack-md">
      <ExportImportSection
        accounts={accounts}
        onDataChanged={onDataChanged}
        onError={onError}
      />

      <BackupRestoreSection
        onDataChanged={onDataChanged}
        onVaultRestored={onVaultRestored}
        onError={onError}
      />

      <div className="dashboard-grid">
        <PasswordSection onDataChanged={onDataChanged} onError={onError} />
        <CalculatorSection onError={onError} />
      </div>

      <UpdatesInfoSection />
    </div>
  );
}
