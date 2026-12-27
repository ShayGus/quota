/**
 * The typed commands the renderer may issue, wrapped as owned operations.
 *
 * Every action here owns its promise and failure path. Nothing in the renderer
 * calls a generated binding directly outside this module and the subscription
 * lifecycle.
 */
import {
  commands,
  type AccountGroupId,
  type AccountId,
  type AppView,
  type FindShortcutStatus,
  type AttemptRef,
  type KeyGroupChoice,
  type BeginConnectionRequest,
  type ConnectionAttemptAccepted,
  type ConnectionAttemptId,
  type OverviewMode,
  type PhoneAddress,
  type PhonePageSettings,
  type PhonePageStatus,
  type Preferences,
  type ProviderPollingPolicy,
  type RefreshReason,
  type IndicatorStyle,
  type SettingsDestination,
  type TokenLogChoices,
  type TokenScope,
  type TokenSettings,
  type UpdateResponse,
} from "../generated/bindings";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { reportAsync, reportSettled, type CommandResult } from "../shared/ipc/report";
import { respondToUpdate } from "../shared/ipc/update";
import { reconcileSnapshot } from "../shared/ipc/subscription";
import {
  acceptAttempt,
  clearAttempt,
  getRendererState,
  setFailure,
} from "../shared/state/store";

/** Records a login-item failure, so the window can say so. */
function reportLaunchAtLogin(operation: string): null {
  setFailure({
    kind: "domain",
    error: {
      kind: "native_operation_failed",
      context: { operation, reason: "the operating system refused the login item" },
    },
  });
  return null;
}

/** The settings the host saved, or the words to show beside the field. */
async function settingsOrReason(
  save: Promise<CommandResult<TokenSettings>>,
  refused: string,
): Promise<TokenSettings | string> {
  try {
    const result = await save;
    if (result.status === "ok") {
      return result.data;
    }
    return result.error.kind === "validation_failed" ||
      result.error.kind === "provider_refused"
      ? result.error.context.reason
      : refused;
  } catch {
    return refused;
  }
}

/** The renderer's command surface. Every function awaits its own failure path. */
export const actions = {
  /** Requests an explicit read. The backend coalesces repeated requests. */
  async refresh(reason: RefreshReason): Promise<void> {
    await reportAsync(commands.refreshAccounts("all", reason));
  },
  /** Starts or stops scheduled reads. */
  async setMonitoring(paused: boolean): Promise<void> {
    await reportAsync(commands.setMonitoringState(paused));
  },
  /** Enables or disables one account. */
  async setAccountEnabled(accountId: AccountId, enabled: boolean): Promise<void> {
    await reportAsync(
      commands.setAccountEnabled({
        account_ref: { id: accountId },
        enabled,
        expected_revision: 0,
      }),
    );
  },
  /** Renames one account. The nickname is presentation only. */
  async renameAccount(accountId: AccountId, nickname: string): Promise<void> {
    await reportAsync(commands.renameAccount({ id: accountId }, nickname));
  },
  /** Shows or hides one account's API key spend limit on its card. */
  async setKeyLimitShown(accountId: AccountId, shown: boolean): Promise<void> {
    await reportAsync(commands.setKeyLimitShown({ id: accountId }, shown));
  },
  /** Puts accounts of one provider in a new group named `name`. */
  async createAccountGroup(
    name: string,
    accountIds: readonly AccountId[],
  ): Promise<void> {
    await reportAsync(
      commands.createAccountGroup(
        name,
        accountIds.map((id) => ({ id })),
      ),
    );
  },
  /** Moves one account into a group, or out of its group with `null`. */
  async setAccountGroup(
    accountId: AccountId,
    groupId: AccountGroupId | null,
  ): Promise<void> {
    await reportAsync(commands.setAccountGroup({ id: accountId }, groupId));
  },
  /** Shows or hides what a group's keys spent together. */
  async setGroupSpendShown(groupId: AccountGroupId, shown: boolean): Promise<void> {
    await reportAsync(commands.setGroupSpendShown(groupId, shown));
  },
  /** Shows or hides one key in its group. */
  async setGroupKeyShown(accountId: AccountId, shown: boolean): Promise<void> {
    await reportAsync(commands.setGroupKeyShown({ id: accountId }, shown));
  },
  /** Renames a group. */
  async renameAccountGroup(groupId: AccountGroupId, name: string): Promise<void> {
    await reportAsync(commands.renameAccountGroup(groupId, name));
  },
  /** Disconnects one account, leaving its same-provider siblings alone. */
  async disconnectAccount(accountId: AccountId): Promise<void> {
    await reportAsync(commands.disconnectAccount({ id: accountId }));
  },
  /** Begins a connection attempt and records the backend-issued identity. */
  async beginConnection(
    request: BeginConnectionRequest,
  ): Promise<ConnectionAttemptAccepted | null> {
    const accepted = await reportAsync(commands.beginConnection(request));
    if (accepted === null) {
      return null;
    }
    acceptAttempt({
      attemptId: accepted.attempt_id,
      revision: 0,
      progress: { kind: "started" },
    });
    return accepted;
  },
  /**
   * Forgets a finished connection attempt once its result is on screen.
   *
   * Only a terminal progress value is dropped, so an attempt that is still
   * running is never forgotten while it is still working.
   */
  clearConnectionAttempt(attemptId: ConnectionAttemptId): void {
    clearAttempt(attemptId);
  },
  /**
   * Re-verifies one account under a new connection generation.
   *
   * This is the real reconnect: the backend bumps the generation and queues a
   * fresh verified read, so it is not the same as opening the account's detail
   * view. A session Quota signs in to on the provider's website is signed in
   * to again first, in the browser the host opens. True once the host took
   * the reconnect, so the widget can say why one it refused did not start.
   */
  async reconnectAccount(accountId: AccountId): Promise<boolean> {
    return (await reportAsync(commands.reconnectAccount({ id: accountId }))) !== null;
  },
  /** Cancels a live attempt or discards a verified candidate. Neither is a failure. */
  async cancelConnection(attempt: AttemptRef): Promise<void> {
    await reportAsync(
      commands
        .cancelConnection(attempt)
        .then((result) =>
          result.status === "error" && result.error.kind === "cancelled"
            ? { status: "ok" as const, data: null }
            : result,
        ),
    );
  },
  /**
   * Confirms one candidate and reports whether the command acknowledged success.
   *
   * A false result can mean a lost reply after a durable save. Verified progress
   * independently closes the wizard, and the subscription reconciles the
   * snapshot. A successful reply reconciles here even if Verified was lost;
   * reconciliation failure does not turn that acknowledgement into a failed save.
   */
  async confirmConnection(
    attempt: AttemptRef,
    nickname: string,
    group: KeyGroupChoice | null = null,
  ): Promise<boolean> {
    const saved = await reportSettled(
      commands.confirmConnection(attempt, nickname, group),
    );
    if (saved) await reconcileSnapshot();
    return saved;
  },
  /** Moves the overview between floating and tray mode. */
  async setOverviewMode(mode: OverviewMode): Promise<void> {
    const result = await reportAsync(commands.setOverviewMode(mode));
    if (result !== null && result.kind === "refused") {
      // The platform refused. The previous state stands, and the reason is typed.
      await this.setAlwaysOnTop(getRendererState().preferences?.always_on_top ?? false);
    }
  },
  /** Sets the independent always-on-top preference. It changes nothing else. */
  async setAlwaysOnTop(alwaysOnTop: boolean): Promise<void> {
    await reportAsync(commands.setOverviewAlwaysOnTop(alwaysOnTop));
  },
  /**
   * Switches between the full window and the mini widget. The host shows the
   * chosen view before it puts the other away, then saves the choice; the
   * tray's check mark follows.
   */
  async setAppView(view: AppView): Promise<void> {
    await reportAsync(commands.setAppView(view));
  },
  /** Whether the shortcut that finds the widget can work here, and does. */
  async findShortcutStatus(): Promise<FindShortcutStatus | null> {
    return reportAsync(commands.findWidgetShortcutStatus());
  },
  /**
   * Changes or turns off the shortcut that finds the widget. The answer is the
   * words for why it was refused, shown beside the setting, or `null`. The
   * saved preference follows through the host's event.
   */
  async setFindShortcut(shortcut: string | null): Promise<string | null> {
    const refused = "That shortcut couldn't be set. Try another.";
    try {
      const result = await commands.setFindWidgetShortcut(shortcut);
      if (result.status === "ok") {
        return null;
      }
      return result.error.kind === "validation_failed"
        ? result.error.context.reason
        : refused;
    } catch {
      return refused;
    }
  },
  /** The phone page's settings, its pairing code, and its paired phones. */
  phone: {
    read: () => reportAsync(commands.getPhonePage()),
    /** Answers the new status, or the words for why the settings were refused. */
    async save(settings: PhonePageSettings): Promise<PhonePageStatus | string> {
      const refused = "The phone page's settings couldn't be saved. Try again.";
      try {
        const result = await commands.savePhonePage(settings);
        if (result.status === "ok") {
          return result.data;
        }
        return result.error.kind === "validation_failed"
          ? result.error.context.reason
          : refused;
      } catch {
        return refused;
      }
    },
    startPairing: () => reportAsync(commands.startPhonePairing()),
    cancelPairing: () => reportSettled(commands.cancelPhonePairing()),
    remove: (phoneId: string) => reportAsync(commands.removePhone(phoneId)),
    removeLimit: () => reportAsync(commands.removePhoneLoginLimit()),
    addresses: () => reportAsync(commands.phoneAddresses()),
    /** Whether the page answers at one of those addresses now. */
    answers: async ({ kind, url }: PhoneAddress) =>
      (await reportAsync(commands.phoneAddressAnswers(kind, url))) === true,
  },
  /** Token counts, which logs are counted, and the keys some accounts need. */
  tokens: {
    usage: () => reportAsync(commands.getTokenUsage()),
    settings: () => reportAsync(commands.getTokenSettings()),
    /** Answers the new settings, or the words for why they were refused. */
    saveLogs: (choices: TokenLogChoices) =>
      settingsOrReason(
        commands.saveTokenLogs(choices),
        "That couldn't be saved. Try again.",
      ),
    clearLogs: () => reportAsync(commands.clearTokenLogs()),
    /** Answers the new settings, or the words for why the key was refused. */
    saveKey: (accountId: AccountId, key: string, scope: TokenScope) =>
      settingsOrReason(
        commands.saveTokenKey({ id: accountId }, key, scope),
        "The key couldn't be saved. Try again.",
      ),
    removeKey: (accountId: AccountId) =>
      reportAsync(commands.removeTokenKey({ id: accountId })),
  },
  /**
   * Asks the host to fit the popover's height to its content. The host decides
   * the height and position inside the work area; a refusal is reported.
   */
  async fitOverviewHeight(contentHeight: number): Promise<void> {
    await reportAsync(commands.fitOverviewHeight(Math.max(0, Math.round(contentHeight))));
  },
  async savePollingPreferences(policy: ProviderPollingPolicy): Promise<void> {
    await reportAsync(commands.setPollingPreferences(policy.provider_id, policy));
  },
  /** Saves the whole preference object. The confirmed object arrives by event. */
  async savePreferences(next: Preferences): Promise<void> {
    await reportAsync(commands.updatePreferences(next));
  },
  /** Shows the settings window, which is the only window that renders settings. */
  async openSettings(destination: SettingsDestination = "general"): Promise<void> {
    await reportAsync(commands.openSettingsWindow(destination));
  },
  async setIndicatorStyle(style: IndicatorStyle): Promise<void> {
    await reportAsync(commands.setIndicatorStyle(style));
  },
  async closeWindow(): Promise<void> {
    await getCurrentWindow().close();
  },
  /** Tells the host which button the update pop-up's person pressed. */
  async respondToUpdate(response: UpdateResponse): Promise<void> {
    await respondToUpdate(response);
  },
  /**
   * Whether Quota is registered to start at login, as the system reports it,
   * or `null` when the system could not be asked.
   */
  async launchAtLogin(): Promise<boolean | null> {
    try {
      return await isEnabled();
    } catch {
      return null;
    }
  },
  /**
   * Registers or removes the login item, then reports the state the system
   * confirms, so the switch never shows a registration that did not happen.
   */
  async setLaunchAtLogin(launch: boolean): Promise<boolean | null> {
    try {
      if (launch) {
        await enable();
      } else {
        await disable();
      }
      return await isEnabled();
    } catch {
      return reportLaunchAtLogin(
        launch ? "enable_launch_at_login" : "disable_launch_at_login",
      );
    }
  },
  /** Opens one provider's usage page in the external browser. */
  async openUsagePage(accountId: AccountId): Promise<void> {
    const provider = getRendererState().snapshot?.accounts.find(
      (account) => account.account_id === accountId,
    )?.provider_id;
    if (provider === undefined) {
      return;
    }
    await reportAsync(commands.openProviderUsagePage(provider));
  },
  /** Drops retained local history for one account. */
  async clearHistory(accountId: AccountId): Promise<void> {
    await reportAsync(commands.clearLocalHistory({ id: accountId }));
  },
  /** Opens GitHub's new-issue form, prefilled by the host with the environment. */
  async openBugReportIssue(): Promise<void> {
    await reportAsync(commands.openBugReportIssue());
  },
  /**
   * Copies the host-built prompt for an AI agent. True once it is on the
   * clipboard, so the window confirms only a copy that happened.
   */
  async copyBugReportPrompt(): Promise<boolean> {
    return reportSettled(commands.copyBugReportPrompt());
  },
  /** Writes a sanitized diagnostic export to a host-resolved destination. */
  async exportDiagnostics(label: string): Promise<string | null> {
    return reportAsync(commands.exportSanitizedDiagnostics(label));
  },
};
