/**
 * The settings window: every panel opens, and each control states a preference
 * by asking the host, then shows only what the host confirms.
 */
import { expect, test } from "./harness";
import { scenario } from "./scenarios";

const PANELS = [
  ["general", "General"],
  ["accounts", "Accounts"],
  ["appearance", "Appearance"],
  ["notifications", "Notifications"],
  ["tokens", "Tokens"],
  ["phone", "Phone"],
  ["privacy", "Privacy"],
  ["diagnostics", "Diagnostics"],
] as const;

test.describe("settings", () => {
  test("every panel opens from the rail", async ({ open }) => {
    const host = await open(scenario("settings"), "#/settings/general");
    const { page } = host;
    await expect(page.getByRole("heading", { name: "Quota settings" })).toBeVisible();
    for (const [id, title] of PANELS) {
      await page
        .getByRole("navigation", { name: "Settings sections" })
        .getByRole("button", { name: title, exact: true })
        .click();
      await expect(page.getByRole("heading", { name: title, level: 3 })).toBeVisible();
      await host.screenshot(`settings-${id}`);
      await host.screenshotFull(`settings-${id}`);
    }
  });

  test("settings wait for the host's preferences instead of guessing", async ({
    open,
  }) => {
    const host = await open(
      scenario("settings", {
        refuse: {
          get_snapshot: {
            kind: "persistence_unavailable",
            context: { owner: "history" },
          },
        },
      }),
      "#/settings/general",
    );
    await expect(
      host.page.getByText("Quota has not received the confirmed preferences"),
    ).toBeVisible();
  });

  test("pausing monitoring asks the host and shows the confirmed state", async ({
    open,
  }) => {
    const host = await open(scenario("settings"), "#/settings/general");
    const pause = host.page.getByRole("switch", { name: "Pause monitoring" });
    await expect(pause).toHaveAttribute("aria-checked", "false");
    await pause.click();
    await expect(pause).toHaveAttribute("aria-checked", "true");
    expect((await host.callsTo("set_monitoring_state")).at(-1)?.args).toEqual({
      paused: true,
    });
  });

  test("launch at login goes through the autostart plugin", async ({ open }) => {
    const host = await open(scenario("settings"), "#/settings/general");
    const toggle = host.page.getByRole("switch", { name: "Launch at login" });
    await expect(toggle).toHaveAttribute("aria-checked", "false");
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-checked", "true");
    expect((await host.callsTo("plugin:autostart|enable")).length).toBe(1);
  });

  test("always on top is its own command", async ({ open }) => {
    const host = await open(scenario("settings"), "#/settings/general");
    await host.page.getByRole("switch", { name: "Always on top" }).click();
    expect((await host.callsTo("set_overview_always_on_top")).at(-1)?.args).toEqual({
      alwaysOnTop: true,
    });
  });

  test("a refused preference save is stated, not silent", async ({ open }) => {
    const host = await open(
      scenario("settings", {
        refuse: {
          update_preferences: {
            kind: "revision_conflict",
            context: { expected: 7, actual: 8 },
          },
        },
      }),
      "#/settings/appearance",
    );
    await host.page.getByRole("button", { name: "Light", exact: true }).click();
    await expect(host.page.getByText("The settings changed elsewhere")).toBeVisible();
  });

  test.describe("accounts", () => {
    test("lists every account and toggles monitoring", async ({ open }) => {
      const host = await open(scenario("settings"), "#/settings/accounts");
      const { page } = host;
      await expect(page.getByRole("article")).toHaveCount(7);
      const codex = page.getByRole("switch", { name: "Monitor Codex Personal Codex" });
      await expect(codex).toHaveAttribute("aria-checked", "true");
      await codex.click();
      await expect(codex).toHaveAttribute("aria-checked", "false");
    });

    test("rename saves the new nickname", async ({ open }) => {
      const host = await open(scenario("settings"), "#/settings/accounts");
      const { page } = host;
      await page
        .getByLabel("Manage Codex Personal Codex")
        .getByRole("button", { name: "Rename" })
        .click();
      const dialog = page.getByRole("dialog", { name: "Rename account" });
      await dialog.getByRole("textbox").fill("Renamed Codex");
      await dialog.getByRole("button", { name: "Save nickname" }).click();
      await expect(page.getByLabel("Manage Codex Renamed Codex")).toBeVisible();
      expect((await host.callsTo("rename_account")).at(-1)?.args).toEqual({
        accountRef: { id: "acct-codex" },
        nickname: "Renamed Codex",
      });
    });

    test("disconnect asks first and removes only that account", async ({ open }) => {
      const host = await open(scenario("settings"), "#/settings/accounts");
      const { page } = host;
      await page
        .getByLabel("Manage Cursor Studio Cursor")
        .getByRole("button", { name: "Disconnect" })
        .click();
      await host.screenshot("settings-disconnect-dialog");
      await page.getByRole("dialog").getByRole("button", { name: "Disconnect" }).click();
      await expect(page.getByRole("article")).toHaveCount(6);
      await expect(page.getByLabel("Manage Cursor Studio Cursor")).toHaveCount(0);
    });
  });

  // Asked for: log reading is off until the person turns it on, and the folders
  // found are suggested rather than read.
  test("logs are counted only once turned on, from the folders chosen", async ({
    open,
  }) => {
    const claude = { source: "claude_code", path: "/home/sam/.claude/projects" } as const;
    const openCode = {
      source: "opencode",
      path: "/home/sam/.local/share/opencode",
    } as const;
    const host = await open(
      scenario("settings", {
        tokenSettings: {
          logs_enabled: false,
          folders: [],
          suggestions: [claude, openCode],
          has_log_counts: false,
          key_accounts: [{ account_id: "acct-openrouter", key_scope: null }],
        },
      }),
      "#/settings/tokens",
    );
    const { page } = host;
    const toggle = page.getByRole("switch", { name: "Count from logs" });
    await expect(toggle).toHaveAttribute("aria-checked", "false");
    await expect(page.getByText(claude.path)).toHaveCount(0);
    await host.screenshot("settings-tokens-off");

    await toggle.click();
    await expect(page.getByText("Found on this computer")).toBeVisible();
    expect((await host.callsTo("save_token_logs")).at(-1)?.args).toEqual({
      choices: { enabled: true, folders: [] },
    });
    await host.screenshot("settings-tokens-found");
    await page.getByRole("button", { name: `Add Claude Code ${claude.path}` }).click();
    await expect(
      page.getByRole("button", { name: `Remove Claude Code ${claude.path}` }),
    ).toBeVisible();
    expect((await host.callsTo("save_token_logs")).at(-1)?.args).toEqual({
      choices: { enabled: true, folders: [claude] },
    });

    await page.getByRole("button", { name: "Add another folder" }).click();
    await page.getByLabel("Tool").selectOption("kimi");
    await page.getByLabel("Folder", { exact: true }).fill("/home/sam/.kimi/sessions");
    await host.screenshotFull("settings-tokens-folder");
    await page.getByRole("button", { name: "Add", exact: true }).click();
    await expect(page.getByText("/home/sam/.kimi/sessions")).toBeVisible();
    await host.screenshot("settings-tokens-logs");
    await host.screenshotFull("settings-tokens-logs");

    // Turned off, what was counted stays until the person deletes it.
    await toggle.click();
    await page.getByRole("button", { name: "Delete" }).click();
    await host.screenshot("settings-tokens-delete");
    expect(await host.callsTo("clear_token_logs")).toHaveLength(0);
    await page.getByRole("dialog").getByRole("button", { name: "Delete" }).click();
    await expect(page.getByText("Counts kept from logs")).toHaveCount(0);
    expect(await host.callsTo("clear_token_logs")).toHaveLength(1);
  });

  // Asked for: every count carries its scope, which OpenRouter's answer does
  // not give, so the person must say it before the key is sent.
  test("an OpenRouter token key is saved only with what it covers", async ({ open }) => {
    const host = await open(
      scenario("settings", {
        tokenSettings: {
          logs_enabled: false,
          folders: [],
          suggestions: [],
          has_log_counts: false,
          key_accounts: [{ account_id: "acct-openrouter", key_scope: null }],
        },
      }),
      "#/settings/tokens",
    );
    const { page } = host;
    await page.getByRole("button", { name: "Add key for Side project" }).click();
    await page.getByLabel("Management key").fill("sk-or-v1-stand-in");
    const save = page.getByRole("button", { name: "Check and save" });
    await expect(save).toBeDisabled();
    await page.getByLabel("One workspace").check();
    await host.screenshot("settings-tokens-key");
    await save.click();
    await expect(page.getByText("Its key counts one workspace.")).toBeVisible();
    expect((await host.callsTo("save_token_key")).at(-1)?.args).toEqual({
      accountRef: { id: "acct-openrouter" },
      key: "sk-or-v1-stand-in",
      scope: "one_workspace",
    });
    await expect(page.getByLabel("Management key")).toHaveCount(0);

    await page.getByRole("button", { name: "Remove key for Side project" }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Remove" }).click();
    await expect(
      page.getByRole("button", { name: "Add key for Side project" }),
    ).toBeVisible();
  });

  test("the phone page is turned on, given its address, and pairs a phone", async ({
    open,
  }) => {
    const host = await open(scenario("settings"), "#/settings/phone");
    const { page } = host;
    const toggle = page.getByRole("switch", { name: "Phone page" });
    // Off by default, and nothing to pair while it is.
    await expect(toggle).toHaveAttribute("aria-checked", "false");
    await expect(page.getByRole("button", { name: "Pair a phone" })).toHaveCount(0);
    await toggle.click();
    await host.screenshot("settings-phone-address");

    await page.getByLabel("Address your phone opens").fill("my-computer.example.ts.net");
    await page.getByLabel("Only this Tailscale sign-in").fill("you@example.com");
    await page.getByRole("button", { name: "Save" }).click();
    expect((await host.callsTo("save_phone_page")).at(-1)?.args).toEqual({
      settings: {
        enabled: true,
        port: 47_823,
        host_names: ["my-computer.example.ts.net"],
        tailscale_login: "you@example.com",
      },
    });

    await page.getByRole("button", { name: "Pair a phone" }).click();
    await expect(page.getByLabel("Pairing code")).toHaveText("4071 8256");
    await expect(page.getByText("https://my-computer.example.ts.net")).toBeVisible();
    await host.screenshot("settings-phone-code");
    await host.screenshotFull("settings-phone-code");

    await host.redeemPhoneCode();
    await expect(page.getByLabel("Pairing code")).toHaveCount(0);
    await expect(page.getByText("iPhone", { exact: true })).toBeVisible();
    await host.screenshot("settings-phone-paired");
    await host.screenshotFull("settings-phone-paired");

    await page.getByRole("button", { name: "Remove iPhone" }).click();
    await host.screenshot("settings-phone-remove");
    await page.getByRole("dialog").getByRole("button", { name: "Remove" }).click();
    await expect(page.getByText("iPhone", { exact: true })).toHaveCount(0);
    expect((await host.callsTo("remove_phone")).at(-1)?.args).toEqual({
      phoneId: "phone-1",
    });
  });

  test("an address the phone page cannot use is said beside the field", async ({
    open,
  }) => {
    const host = await open(
      scenario("settings", {
        phonePage: {
          settings: {
            enabled: true,
            port: 47_823,
            host_names: [],
            tailscale_login: null,
          },
          state: { kind: "needs_address" },
          pairing_expires_at: null,
          phones: [],
        },
        refuse: {
          save_phone_page: {
            kind: "validation_failed",
            context: {
              field: "host_names",
              reason: "Use an address such as my-computer.example.ts.net.",
            },
          },
        },
      }),
      "#/settings/phone",
    );
    await host.page.getByLabel("Address your phone opens").fill("not an address!");
    await host.page.getByRole("button", { name: "Save" }).click();
    await expect(host.page.getByRole("alert")).toContainText(
      "Use an address such as my-computer.example.ts.net.",
    );
  });

  test("a phone is paired only under saved settings, and a bad port is said", async ({
    open,
  }) => {
    const host = await open(
      scenario("settings", {
        phonePage: {
          settings: {
            enabled: true,
            port: 47_823,
            host_names: ["my-computer.example.ts.net"],
            tailscale_login: null,
          },
          state: { kind: "serving" },
          pairing_expires_at: null,
          phones: [],
        },
      }),
      "#/settings/phone",
    );
    const { page } = host;
    const address = page.getByLabel("Address your phone opens");
    const save = page.getByRole("button", { name: "Save" });
    const pair = page.getByRole("button", { name: "Pair a phone" });
    await expect(pair).toBeVisible();

    await page.getByLabel("Only this Tailscale sign-in").fill("you@example.com");
    await expect(pair).toHaveCount(0);
    await host.screenshot("settings-phone-unsaved");
    await save.click();
    await expect(pair).toBeVisible();

    // Cleaned up, this is the address already saved.
    await address.fill("https://my-computer.example.ts.net/");
    await save.click();
    await expect(address).toHaveValue("my-computer.example.ts.net");
    await expect(save).toHaveCount(0);

    const saved = (await host.callsTo("save_phone_page")).length;
    await page.getByText("Port", { exact: true }).click();
    const port = page.getByRole("textbox", { name: "Port" });
    for (const wrong of ["80", "1023", "65536", "none"]) {
      await port.fill(wrong);
      await save.click();
      await expect(page.getByRole("alert")).toHaveText("Use a port from 1024 to 65535.");
    }
    await host.screenshot("settings-phone-port");
    expect(await host.callsTo("save_phone_page")).toHaveLength(saved);
    await port.fill("1024");
    await expect(page.getByRole("alert")).toHaveCount(0);
    await save.click();
    expect((await host.callsTo("save_phone_page")).at(-1)?.args).toMatchObject({
      settings: { port: 1024 },
    });
  });

  test("diagnostics export reports where it saved", async ({ open }) => {
    const host = await open(scenario("settings"), "#/settings/diagnostics");
    await host.page.getByRole("button", { name: "Export diagnostics" }).click();
    await expect(
      host.page.getByText("Saved to /tmp/quota-diagnostics.json"),
    ).toBeVisible();
  });

  test("notifications switch saves the whole preference object", async ({ open }) => {
    const host = await open(scenario("settings"), "#/settings/notifications");
    await host.page.getByRole("switch", { name: "Enable notifications" }).click();
    const saved = (await host.callsTo("update_preferences")).at(-1)?.args as {
      preferences: { notifications: { enabled: boolean } };
    };
    expect(saved.preferences.notifications.enabled).toBe(true);
  });
});
