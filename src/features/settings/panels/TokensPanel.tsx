/**
 * The token count settings.
 *
 * No log is read until the person turns it on, and then only in the folders
 * listed here. Folders found on the computer are offered, never added.
 * OpenRouter gives its counts only to a separate key, which is asked for here
 * with what it covers, because its answer does not say.
 */
import { useEffect, useId, useState, type JSX, type ReactNode } from "react";

import type {
  AccountId,
  AccountSnapshot,
  Preferences,
  TokenFolder,
  TokenFolderState,
  TokenKeyAccount,
  TokenLogChoices,
  TokenLogSource,
  TokenScope,
  TokenSettings,
} from "../../../generated/bindings";
import { displayName } from "../../../shared/format/alias";
import { providerLabel } from "../../../shared/format/provider";
import { TOKEN_TOOLS, toolMark, toolName } from "../../../shared/format/tokens";
import { launch } from "../../../shared/ipc/report";
import { Dialog } from "../../../shared/ui/Dialog";
import { ProviderMark } from "../../../shared/ui/ProviderMark";
import { Select, SettingRow, SettingsTitle, Switch } from "../Primitives";

/** How often the panel looks again while a listed folder waits to be read. */
export const FOLDER_POLL_MS = 2000;

/** What the panel may ask the host to do. */
export interface TokenActions {
  readonly settings: () => Promise<TokenSettings | null>;
  /** Answers the new settings, or the words for why they were refused. */
  readonly saveLogs: (choices: TokenLogChoices) => Promise<TokenSettings | string>;
  readonly clearLogs: () => Promise<TokenSettings | null>;
  /** Answers the new settings, or the words for why the key was refused. */
  readonly saveKey: (
    accountId: AccountId,
    key: string,
    scope: TokenScope,
  ) => Promise<TokenSettings | string>;
  readonly removeKey: (accountId: AccountId) => Promise<TokenSettings | null>;
}

export function TokensPanel({
  preferences,
  accounts,
  actions,
}: {
  readonly preferences: Preferences;
  readonly accounts: readonly AccountSnapshot[];
  readonly actions: TokenActions;
}): JSX.Element {
  const [settings, setSettings] = useState<TokenSettings | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [clearing, setClearing] = useState(false);
  const waiting =
    settings?.logs_enabled === true &&
    settings.folders.some(({ state }) => state === "waiting");

  useEffect(() => {
    let current = true;
    const read = (): void => {
      launch(
        actions.settings().then((next) => {
          if (current && next !== null) setSettings(next);
        }),
      );
    };
    read();
    const timer = waiting ? window.setInterval(read, FOLDER_POLL_MS) : undefined;
    return () => {
      current = false;
      window.clearInterval(timer);
    };
  }, [actions, waiting]);

  /** Saves, and answers whether the host took it. */
  const save = async (choices: TokenLogChoices): Promise<boolean> => {
    setProblem(null);
    const answer = await actions.saveLogs(choices);
    if (typeof answer === "string") {
      setProblem(answer);
      return false;
    }
    setSettings(answer);
    return true;
  };
  const take = (answer: Promise<TokenSettings | null>): void => {
    launch(
      answer.then((next) => {
        if (next !== null) setSettings(next);
      }),
    );
  };

  return (
    <>
      <SettingsTitle
        title="Tokens"
        intro="Codex's counts come with its account. The others need this computer's logs or a key."
      />
      {settings === null ? null : (
        <>
          <SettingRow
            label="Count from logs"
            description="Reads the logs Claude Code, OpenCode, Kimi and Grok keep on this computer. Quota keeps the token counts, never the conversations."
            control={
              <Switch
                checked={settings.logs_enabled}
                label="Count from logs"
                onChange={(enabled) => {
                  launch(save({ enabled, folders: listed(settings) }));
                }}
              />
            }
          />
          {settings.logs_enabled ? (
            <Folders settings={settings} problem={problem} onSave={save} />
          ) : (
            <>
              {problem === null ? null : (
                <p className="phone-problem" role="alert">
                  {problem}
                </p>
              )}
              {settings.has_log_counts ? (
                <SettingRow
                  label="Counts kept from logs"
                  description="They show again when you turn this back on."
                  control={
                    <button
                      type="button"
                      className="button danger"
                      onClick={() => {
                        setClearing(true);
                      }}
                    >
                      Delete
                    </button>
                  }
                />
              ) : null}
            </>
          )}
          {settings.key_accounts.length === 0 ? null : (
            <h4 className="phone-list-title">{providerLabel("openrouter")}</h4>
          )}
          {settings.key_accounts.map((entry) => {
            const account = accounts.find(
              ({ account_id }) => account_id === entry.account_id,
            );
            return account === undefined ? null : (
              <KeyRow
                key={entry.account_id}
                entry={entry}
                name={displayName(preferences, accounts, account)}
                onSave={async (key, scope) => {
                  const answer = await actions.saveKey(entry.account_id, key, scope);
                  if (typeof answer === "string") return answer;
                  setSettings(answer);
                  return null;
                }}
                onRemove={() => {
                  take(actions.removeKey(entry.account_id));
                }}
              />
            );
          })}
        </>
      )}
      {clearing ? (
        <Dialog
          title="Delete the counts from logs?"
          confirmLabel="Delete"
          onConfirm={() => {
            take(actions.clearLogs());
          }}
          onClose={() => {
            setClearing(false);
          }}
        >
          <p>
            The logs stay. Days whose logs are already gone, such as Claude Code&apos;s
            after 30 days, cannot be counted again.
          </p>
        </Dialog>
      ) : null}
    </>
  );
}

function listed(settings: TokenSettings): TokenFolder[] {
  return settings.folders.map(({ folder }) => folder);
}

/** What to say about a folder. One that was read needs no words. */
const STATES: Record<TokenFolderState, string | null> = {
  read: null,
  waiting: "Not read yet",
  missing: "Not found",
  unreadable: "Some of it could not be read",
  wsl_stopped: "Read when WSL is running. Quota does not start it.",
};

/** The folders read, the ones found, and a folded form for any other. */
function Folders({
  settings,
  problem,
  onSave,
}: {
  readonly settings: TokenSettings;
  readonly problem: string | null;
  readonly onSave: (choices: TokenLogChoices) => Promise<boolean>;
}): JSX.Element {
  const [adding, setAdding] = useState(false);
  const folders = listed(settings);
  const add = (more: readonly TokenFolder[]): Promise<boolean> =>
    onSave({ enabled: true, folders: [...folders, ...more] });
  return (
    <>
      {settings.folders.length === 0 ? null : (
        <h4 className="phone-list-title">Folders read</h4>
      )}
      {settings.folders.map(({ folder, state }) => (
        <FolderRow
          key={`${folder.source} ${folder.path}`}
          folder={folder}
          note={STATES[state]}
          action="Remove"
          onAction={() => {
            launch(
              onSave({
                enabled: true,
                folders: folders.filter((other) => other !== folder),
              }),
            );
          }}
        />
      ))}
      {settings.suggestions.length === 0 ? null : (
        <div className="token-found">
          <h4 className="phone-list-title">Found on this computer</h4>
          {settings.suggestions.length === 1 ? null : (
            <button
              type="button"
              className="text-btn"
              onClick={() => {
                launch(add(settings.suggestions));
              }}
            >
              Add all {settings.suggestions.length}
            </button>
          )}
        </div>
      )}
      {settings.suggestions.map((folder) => (
        <FolderRow
          key={`${folder.source} ${folder.path}`}
          folder={folder}
          note={null}
          action="Add"
          onAction={() => {
            launch(add([folder]));
          }}
        />
      ))}
      {adding ? (
        <FolderForm
          onAdd={async (folder) => {
            if (await add([folder])) setAdding(false);
          }}
          onCancel={() => {
            setAdding(false);
          }}
        />
      ) : (
        <button
          type="button"
          className="text-btn token-other"
          onClick={() => {
            setAdding(true);
          }}
        >
          Add another folder
        </button>
      )}
      {problem === null ? null : (
        <p className="phone-problem" role="alert">
          {problem}
        </p>
      )}
    </>
  );
}

function FolderRow({
  folder,
  note,
  action,
  onAction,
}: {
  readonly folder: TokenFolder;
  readonly note: string | null;
  readonly action: "Add" | "Remove";
  readonly onAction: () => void;
}): JSX.Element {
  const name = toolName(folder.source);
  return (
    <div className="setting-row token-folder">
      <ProviderMark providerId={toolMark(folder.source)} />
      <div>
        <span className="setting-label">{name}</span>
        <code>{folder.path}</code>
        {note === null ? null : <p>{note}</p>}
      </div>
      <button
        type="button"
        className="button"
        aria-label={`${action} ${name} ${folder.path}`}
        onClick={onAction}
      >
        {action}
      </button>
    </div>
  );
}

function FolderForm({
  onAdd,
  onCancel,
}: {
  readonly onAdd: (folder: TokenFolder) => Promise<void>;
  readonly onCancel: () => void;
}): JSX.Element {
  const id = useId();
  const [source, setSource] = useState<TokenLogSource>("claude_code");
  const [path, setPath] = useState("");
  return (
    <form
      className="token-form"
      onSubmit={(event) => {
        event.preventDefault();
        launch(onAdd({ source, path: path.trim() }));
      }}
    >
      <div className="token-form-row">
        <Select
          label="Tool"
          value={source}
          options={TOKEN_TOOLS.map((tool) => [tool, toolName(tool)] as const)}
          onChange={setSource}
        />
        <label className="sr-only" htmlFor={`${id}-path`}>
          Folder
        </label>
        <input
          id={`${id}-path`}
          type="text"
          autoComplete="off"
          spellCheck={false}
          placeholder="The folder's whole path"
          value={path}
          onChange={(event) => {
            setPath(event.currentTarget.value);
          }}
        />
      </div>
      <FormButtons label="Add" disabled={path.trim() === ""} onCancel={onCancel} />
    </form>
  );
}

function FormButtons({
  label,
  disabled,
  onCancel,
}: {
  readonly label: string;
  readonly disabled: boolean;
  readonly onCancel: () => void;
}): JSX.Element {
  return (
    <div className="button-row">
      <button type="submit" className="button primary" disabled={disabled}>
        {label}
      </button>
      <button type="button" className="button" onClick={onCancel}>
        Cancel
      </button>
    </div>
  );
}

const KEY_COVERS: Record<TokenScope, string> = {
  whole_account: "Its key counts the whole account.",
  one_workspace: "Its key counts one workspace.",
  this_computer: "",
};

/** One account whose tokens need a key: the key it has, or a form for one. */
function KeyRow({
  entry,
  name,
  onSave,
  onRemove,
}: {
  readonly entry: TokenKeyAccount;
  readonly name: string;
  /** Answers why the key was refused, or `null`. */
  readonly onSave: (key: string, scope: TokenScope) => Promise<string | null>;
  readonly onRemove: () => void;
}): JSX.Element {
  const [open, setOpen] = useState<"form" | "remove" | null>(null);
  const has = entry.key_scope !== null;
  const button = (label: string, next: "form" | "remove"): ReactNode => (
    <button
      type="button"
      className="button"
      aria-label={`${label} for ${name}`}
      onClick={() => {
        setOpen(next);
      }}
    >
      {label}
    </button>
  );
  return (
    <>
      <SettingRow
        label={name}
        description={
          entry.key_scope === null
            ? "OpenRouter gives token counts only to a management key."
            : KEY_COVERS[entry.key_scope]
        }
        control={
          open === "form" ? (
            <span />
          ) : (
            <div className="button-row">
              {has ? button("Remove key", "remove") : null}
              {button(has ? "Replace key" : "Add key", "form")}
            </div>
          )
        }
      />
      {open === "form" ? (
        <KeyForm
          onSave={async (key, scope) => {
            const refused = await onSave(key, scope);
            if (refused === null) setOpen(null);
            return refused;
          }}
          onCancel={() => {
            setOpen(null);
          }}
        />
      ) : null}
      {open === "remove" ? (
        <Dialog
          title={`Remove the token key for ${name}?`}
          confirmLabel="Remove"
          onConfirm={onRemove}
          onClose={() => {
            setOpen(null);
          }}
        >
          <p>
            Its token counts are deleted too. The account stays connected, and the key
            still works until you delete it on OpenRouter.
          </p>
        </Dialog>
      ) : null}
    </>
  );
}

const SCOPES: readonly (readonly [TokenScope, string])[] = [
  ["one_workspace", "One workspace"],
  ["whole_account", "The whole account"],
];

function KeyForm({
  onSave,
  onCancel,
}: {
  readonly onSave: (key: string, scope: TokenScope) => Promise<string | null>;
  readonly onCancel: () => void;
}): JSX.Element {
  const id = useId();
  const [key, setKey] = useState("");
  const [scope, setScope] = useState<TokenScope | null>(null);
  const [checking, setChecking] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  return (
    <form
      className="token-form"
      onSubmit={(event) => {
        event.preventDefault();
        if (scope === null) return;
        setProblem(null);
        setChecking(true);
        launch(
          onSave(key.trim(), scope).then((refused) => {
            setChecking(false);
            setProblem(refused);
          }),
        );
      }}
    >
      <label className="field-label" htmlFor={`${id}-key`}>
        Management key
      </label>
      <input
        id={`${id}-key`}
        type="password"
        autoComplete="off"
        spellCheck={false}
        value={key}
        aria-describedby={`${id}-hint`}
        onChange={(event) => {
          setKey(event.currentTarget.value);
        }}
      />
      <div className="form-hint" id={`${id}-hint`}>
        A workspace key with only the <code>activity:read</code> permission is enough.
      </div>
      <fieldset>
        <legend className="field-label">What it covers</legend>
        {SCOPES.map(([value, text]) => (
          <label key={value}>
            <input
              type="radio"
              name={`${id}-scope`}
              value={value}
              checked={scope === value}
              onChange={() => {
                setScope(value);
              }}
            />
            {text}
          </label>
        ))}
      </fieldset>
      {problem === null ? null : (
        <p className="phone-problem" role="alert">
          {problem}
        </p>
      )}
      <FormButtons
        label={checking ? "Checking…" : "Check and save"}
        disabled={checking || key.trim() === "" || scope === null}
        onCancel={onCancel}
      />
    </form>
  );
}
