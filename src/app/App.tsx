/**
 * Quota's application root.
 *
 * The renderer owns presentation state only: the current view. Every account
 * value comes from the snapshot store, and every mutation is a typed command
 * (spec 7.8.3).
 */
import { useEffect, useRef, useState, type JSX } from "react";

import { AccountDetail } from "../features/accounts/AccountDetail";
import { Overview } from "../features/overview/Overview";
import type { OverviewFilter } from "../features/overview/OverviewToolbar";
import { Settings, type SettingsActions } from "../features/settings/Settings";
import { ReleaseNotesWindow } from "../features/update/ReleaseNotes";
import { UpdateWindow } from "../features/update/UpdatePrompt";
import { useUpdatePrompt } from "../features/update/useUpdatePrompt";
import { Widget } from "../features/widget/Widget";
import type { AccountId, QuotaWindowId } from "../generated/bindings";
import {
  describeCommandError,
  describeTransportFailure,
  launch,
} from "../shared/ipc/report";
import { getRendererState } from "../shared/state/store";
import type { RendererFailure, RendererState } from "../shared/state/types";
import { useRendererState } from "../shared/state/useRendererState";
import { Icon } from "../shared/ui/Icon";
import { refreshMessage, Toast, type ToastMessage } from "../shared/ui/RefreshNotice";
import { PROMPT_COPIED } from "../shared/ui/ReportBug";
import { useNow } from "../shared/ui/useNow";
import { actions } from "./actions";
import { AppHeader, SettingsHeader } from "./AppHeader";
import { AppBoundary, FeatureBoundary } from "./ErrorBoundary";
import {
  initialTarget,
  listenForNavigation,
  showInPopover,
  type PopoverTarget,
} from "../shared/ipc/navigation";
import { useFitContentHeight } from "./useFitContentHeight";
import { useSnapshotSubscription } from "./useSnapshotSubscription";
import { useTheme } from "./useTheme";
import { useTokenUsage } from "./useTokenUsage";

/**
 * Which surface the popover is showing.
 *
 * Settings has no entry here: it belongs to its own window, whose capability is
 * the only one that may save preferences. The popover asks the host to show it.
 */
type View =
  | { readonly name: "overview" }
  | {
      readonly name: "detail";
      readonly id: AccountId;
      readonly windowId: QuotaWindowId | null;
    };

/** The settings actions, wired to the typed commands. */
const settingsActions: SettingsActions = {
  setMonitoring: (paused) => {
    launch(actions.setMonitoring(paused));
  },
  savePollingPreferences: (policy) => {
    launch(actions.savePollingPreferences(policy));
  },
  savePreferences: (next) => {
    launch(actions.savePreferences(next));
  },
  setAlwaysOnTop: (alwaysOnTop) => {
    launch(actions.setAlwaysOnTop(alwaysOnTop));
  },
  setAppView: (view) => {
    launch(actions.setAppView(view));
  },
  findShortcutStatus: () => actions.findShortcutStatus(),
  setFindShortcut: (shortcut) => actions.setFindShortcut(shortcut),
  setOverviewMode: (mode) => {
    launch(actions.setOverviewMode(mode));
  },
  setAccountEnabled: (accountId, enabled) => {
    launch(actions.setAccountEnabled(accountId, enabled));
  },
  renameAccount: (accountId, nickname) => {
    launch(actions.renameAccount(accountId, nickname));
  },
  setKeyLimitShown: (accountId, shown) => {
    launch(actions.setKeyLimitShown(accountId, shown));
  },
  createAccountGroup: (name, accountIds) => {
    launch(actions.createAccountGroup(name, accountIds));
  },
  setAccountGroup: (accountId, groupId) => {
    launch(actions.setAccountGroup(accountId, groupId));
  },
  setGroupSpendShown: (groupId, shown) => {
    launch(actions.setGroupSpendShown(groupId, shown));
  },
  setGroupKeyShown: (accountId, shown) => {
    launch(actions.setGroupKeyShown(accountId, shown));
  },
  renameAccountGroup: (groupId, name) => {
    launch(actions.renameAccountGroup(groupId, name));
  },
  disconnectAccount: (accountId) => {
    launch(actions.disconnectAccount(accountId));
  },
  openUsagePage: (accountId) => {
    launch(actions.openUsagePage(accountId));
  },
  beginConnection: async (request) => {
    const accepted = await actions.beginConnection(request);
    return accepted === null ? null : { id: accepted.attempt_id };
  },
  cancelConnection: (attempt) => actions.cancelConnection(attempt),
  confirmConnection: (attempt, nickname, group) =>
    actions.confirmConnection(attempt, nickname, group),
  reconnectAccount: async (accountId) => {
    await actions.reconnectAccount(accountId);
  },
  clearHistory: (accountId) => {
    launch(actions.clearHistory(accountId));
  },
  phone: actions.phone,
  tokens: actions.tokens,
  exportDiagnostics: (label) => actions.exportDiagnostics(label),
  openBugReportIssue: () => actions.openBugReportIssue(),
  copyBugReportPrompt: () => actions.copyBugReportPrompt(),
  launchAtLogin: () => actions.launchAtLogin(),
  setLaunchAtLogin: (launch) => actions.setLaunchAtLogin(launch),
  showOverview: () => {
    launch(showInPopover({ view: "overview" }));
  },
  showAccountDetail: (accountId) => {
    launch(showInPopover({ view: "detail", accountId, windowId: null }));
  },
};

/** The words for a failed command, as a toast states them. */
function failureText(failure: RendererFailure): string {
  return failure.kind === "domain"
    ? describeCommandError(failure.error)
    : describeTransportFailure(failure.failure);
}

/**
 * The toast for the latest failure. A command that the host refuses is stated
 * where the person acted, instead of failing silently.
 */
function useFailureToast(
  failure: RendererFailure | null,
  show: (message: ToastMessage) => void,
): void {
  useEffect(() => {
    if (failure !== null) {
      show({ text: failureText(failure) });
    }
  }, [failure, show]);
}

/** The window root, inside the application-level boundary. */
export function App(): JSX.Element {
  useSnapshotSubscription();
  return (
    <AppBoundary>
      <QuotaWindow />
    </AppBoundary>
  );
}

/** Closes the window this page is in. */
function closeThisWindow(): void {
  launch(actions.closeWindow());
}

/** The update pop-up's window, including the installing and failure states. */
function UpdatePopup(): JSX.Element {
  const prompt = useUpdatePrompt();
  return (
    <FeatureBoundary surface="update">
      <UpdateWindow
        prompt={prompt}
        onRespond={(response) => {
          launch(actions.respondToUpdate(response));
        }}
      />
    </FeatureBoundary>
  );
}

/** The window: the update pop-up, the settings window, the mini widget, or the popover. */
function QuotaWindow(): JSX.Element {
  const state = useRendererState();
  useTheme(state);
  // The settings window is opened with this hash and is the only window whose
  // capability may save preferences, so it is the only window that renders it.
  const isSettingsWindow = window.location.hash.startsWith("#/settings");
  const [toast, setToast] = useState<ToastMessage | null>(null);
  useFailureToast(state.failure, setToast);
  // What's new is opened by the host with its own hash, on a new version's first run.
  if (window.location.hash.startsWith("#/release-notes")) {
    return (
      <FeatureBoundary surface="release notes">
        <ReleaseNotesWindow onClose={closeThisWindow} />
      </FeatureBoundary>
    );
  }
  // The update pop-up is opened by the host with its own hash.
  if (window.location.hash.startsWith("#/update")) {
    return <UpdatePopup />;
  }
  // The widget window is opened with its own hash. It is the compact view of
  // the app: it switches back to the full window, and reconnects an account
  // the same way the full window's Reconnect does.
  if (window.location.hash.startsWith("#/widget")) {
    return (
      <FeatureBoundary surface="widget">
        <Widget
          state={state}
          onExpand={() => {
            launch(actions.setAppView("overview"));
          }}
          onReconnect={async (accountId) => {
            // The widget has no toast, so a refused reconnect comes back as
            // the words the full window's toast would show for it.
            if (await actions.reconnectAccount(accountId)) {
              return null;
            }
            const failure = getRendererState().failure;
            return failure === null ? null : failureText(failure);
          }}
        />
      </FeatureBoundary>
    );
  }
  if (isSettingsWindow) {
    return (
      <div className="window settings-window">
        <SettingsHeader />
        <FeatureBoundary surface="settings">
          <Settings state={state} actions={settingsActions} />
        </FeatureBoundary>
        <Toast message={toast} />
      </div>
    );
  }
  return <Popover state={state} toast={toast} onToast={setToast} />;
}

/** The popover surface for a navigation target. */
function viewOf(target: PopoverTarget): View {
  return target.view === "detail"
    ? { name: "detail", id: target.accountId, windowId: target.windowId }
    : { name: "overview" };
}

/** The popover: header, the current surface, and footer. */
function Popover({
  state,
  toast,
  onToast,
}: {
  readonly state: RendererState;
  readonly toast: ToastMessage | null;
  readonly onToast: (message: ToastMessage) => void;
}): JSX.Element {
  // A full window created for a surface, as settings' Details asks for while
  // the widget is the view, opens at it.
  const [view, setView] = useState<View>(() =>
    viewOf(initialTarget(window.location.hash)),
  );
  // The filter belongs to the window rather than the list, so returning from
  // details keeps it.
  const [filter, setFilter] = useState<OverviewFilter>("all");
  const now = useNow();
  const tokenReadings = useTokenUsage(state.snapshot?.revision ?? null);

  const account =
    view.name === "detail" && state.snapshot !== null
      ? (state.snapshot.accounts.find((candidate) => candidate.account_id === view.id) ??
        null)
      : null;
  const surface = view.name === "detail" && account === null ? "overview" : view.name;

  // Adding an account happens in the settings window, on its add-account page.
  const openConnect = (): void => {
    launch(actions.openSettings("connect"));
  };

  useEffect(() => {
    // Fit returns the overview to its default state: all accounts, no detail.
    const fit = (): void => {
      setFilter("all");
      setView({ name: "overview" });
    };
    window.addEventListener("quota-fit-overview", fit);
    return () => {
      window.removeEventListener("quota-fit-overview", fit);
    };
  }, []);

  useEffect(() => {
    let stop: (() => void) | null = null;
    let stopped = false;
    launch(
      listenForNavigation((target) => {
        // Settings asked the host for a surface of the full window; the host
        // has already made the full window the view.
        setView(viewOf(target));
      }).then((detach) => {
        if (stopped) {
          detach();
        } else {
          stop = detach;
        }
      }),
    );
    return () => {
      stopped = true;
      stop?.();
    };
  }, []);

  useEffect(() => {
    // Escape steps back to the overview; from the overview it hides the popover.
    const onKey = (event: KeyboardEvent): void => {
      if (event.key !== "Escape" || event.defaultPrevented) {
        return;
      }
      if (document.querySelector("dialog[open]") !== null) {
        return;
      }
      event.preventDefault();
      if (surface === "overview") {
        launch(actions.closeWindow());
      } else {
        setView({ name: "overview" });
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
    };
  }, [surface]);

  const pinned = state.preferences?.overview_mode === "floating";
  const root = useRef<HTMLDivElement | null>(null);
  useFitContentHeight(root);

  return (
    <div className={`window popover${pinned ? " pinned" : ""}`} ref={root}>
      <AppHeader
        state={state}
        onSettings={() => {
          launch(actions.openSettings());
        }}
        report={{
          openIssue: () => actions.openBugReportIssue(),
          copyPrompt: () => actions.copyBugReportPrompt(),
          onCopied: () => {
            onToast({ text: PROMPT_COPIED });
          },
        }}
        onRefresh={() => {
          onToast({
            text: refreshMessage(
              state.snapshot?.accounts ?? [],
              state.preferences,
              Date.now(),
            ),
          });
          launch(actions.refresh("user_requested"));
        }}
      />
      <main className="app-main">
        {account !== null && view.name === "detail" ? (
          <FeatureBoundary surface="quota detail">
            <AccountDetail
              key={`${account.account_id}:${view.windowId ?? ""}`}
              account={account}
              windowId={view.windowId}
              preferences={state.preferences}
              accounts={state.snapshot?.accounts ?? []}
              now={now}
              onUsagePage={() => {
                launch(actions.openUsagePage(account.account_id));
              }}
              onManageAccounts={() => {
                launch(actions.openSettings("accounts"));
              }}
              onBack={() => {
                setView({ name: "overview" });
              }}
            />
          </FeatureBoundary>
        ) : (
          <FeatureBoundary surface="overview">
            <Overview
              filter={filter}
              onFilter={setFilter}
              onAddAccount={openConnect}
              onIndicatorStyle={(next) => {
                launch(actions.setIndicatorStyle(next));
              }}
              state={state}
              tokenReadings={tokenReadings}
              onTokenSettings={() => {
                launch(actions.openSettings("tokens"));
              }}
              onUsagePage={(accountId) => {
                launch(actions.openUsagePage(accountId));
              }}
              onOpenAccount={(accountId) => {
                setView({ name: "detail", id: accountId, windowId: null });
              }}
              onOpenWindow={(accountId, windowId) => {
                setView({ name: "detail", id: accountId, windowId });
              }}
              onResume={() => {
                launch(actions.setMonitoring(false));
              }}
              onReconnect={(accountId) => {
                // Reconnecting re-verifies the credential under a new generation.
                // Opening the detail view is a different thing and does not do it.
                launch(actions.reconnectAccount(accountId));
              }}
              onEnable={(accountId) => {
                launch(actions.setAccountEnabled(accountId, true));
              }}
              onAddKey={(groupId) => {
                launch(actions.openSettings({ add_key: { group_id: groupId } }));
              }}
            />
          </FeatureBoundary>
        )}
      </main>
      <PopoverFooter state={state} onAddAccount={openConnect} />
      <Toast message={toast} />
    </div>
  );
}

/** The popover footer: what the backend is doing, and Add account. */
function PopoverFooter({
  state,
  onAddAccount,
}: {
  readonly state: RendererState;
  readonly onAddAccount: () => void;
}): JSX.Element {
  const link = state.link;
  const paused = state.monitoring?.kind === "paused";
  const refreshing =
    state.snapshot?.accounts.some((account) => account.fetch_state === "fetching") ??
    false;
  const storage =
    state.persistence === null || state.persistence.kind === "available"
      ? ""
      : state.persistence.kind === "degraded"
        ? " · storage degraded"
        : " · storage needs repair";
  const label =
    link === "connecting"
      ? "Connecting to Quota…"
      : link === "reconciling"
        ? "Reconciling with Quota…"
        : link === "unavailable"
          ? "Quota is not reachable"
          : refreshing
            ? "Refreshing…"
            : paused
              ? "Monitoring paused"
              : "Local only · monitoring active";
  return (
    <footer className="app-footer">
      <span className="footer-state">
        <Icon name={paused ? "pause" : "shield"} />
        {label}
        {storage}
      </span>
      <button type="button" className="text-btn" onClick={onAddAccount}>
        <Icon name="plus" />
        Add account
      </button>
    </footer>
  );
}
