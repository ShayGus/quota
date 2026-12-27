/**
 * Settings, Phone: turning the page on is enough. The panel shows the page's
 * private address as a QR code with the one-time code beside it, or says what
 * keeps a phone from it.
 *
 * Intent: the approved plan for the phone setup, screen by screen. The host's
 * side of it is tested in `src-tauri/src/phone` and `tests/e2e/phone.e2e.ts`.
 */
import type { PhonePageStatus, PhoneProblem } from "../../src/generated/bindings";
import { qrTextIn } from "../support/qr";
import { expect, test } from "./harness";
import { defaultPreferences, scenario } from "./scenarios";

const ADDRESS = "https://my-computer.example.ts.net/";
const PHONE_PANEL = "#/settings/phone";

/** A page left on, with an address Tailscale gave it. */
function pageOn(over: Partial<PhonePageStatus> = {}): PhonePageStatus {
  return {
    settings: { enabled: true, port: 47_823, host_names: [] },
    tailscale_login: null,
    state: { kind: "serving" },
    pairing_expires_at: null,
    phones: [],
    ...over,
  };
}

test.describe("the phone settings", () => {
  test("turning the page on shows a QR code beside its code, and pairs a phone", async ({
    open,
  }) => {
    const host = await open(scenario("settings"), PHONE_PANEL);
    const { page } = host;
    const toggle = page.getByRole("switch", { name: "Phone page" });
    // Off by default, and nothing to pair or fill in while it is.
    await expect(toggle).toHaveAttribute("aria-checked", "false");
    await expect(page.getByRole("button", { name: "Pair a phone" })).toHaveCount(0);
    await expect(page.getByText("Use another private network")).toHaveCount(0);
    await host.screenshot("settings-phone-off");

    await toggle.click();
    await expect(page.getByLabel("Pairing code")).toHaveText("4071 8256");
    expect((await host.callsTo("save_phone_page")).at(-1)?.args).toEqual({
      settings: { enabled: true, port: 47_823, host_names: [] },
    });
    // The picture holds the address and nothing else: not the code.
    expect(qrTextIn(await page.screenshot())).toBe(ADDRESS);
    await expect(page.getByRole("img", { name: `QR code for ${ADDRESS}` })).toBeVisible();
    await expect(page.getByText("Works once, for 10 more minutes.")).toBeVisible();
    await expect(page.getByLabel("Address your phone opens")).toBeHidden();
    await host.screenshot("settings-phone-code");
    await host.screenshotFull("settings-phone-code");

    await host.redeemPhoneCode();
    await expect(page.getByLabel("Pairing code")).toHaveCount(0);
    await expect(page.getByText("iPhone", { exact: true })).toBeVisible();
    await host.screenshot("settings-phone-paired");

    await page.getByRole("button", { name: "Remove iPhone" }).click();
    await host.screenshot("settings-phone-remove");
    await page.getByRole("dialog").getByRole("button", { name: "Remove" }).click();
    await expect(page.getByText("iPhone", { exact: true })).toHaveCount(0);
    expect((await host.callsTo("remove_phone")).at(-1)?.args).toEqual({
      phoneId: "phone-1",
    });
  });

  test("the QR code can be scanned in the light theme and in a narrow window", async ({
    open,
  }) => {
    const light = defaultPreferences({ theme: "light" });
    const host = await open(scenario("settings", { preferences: light }), PHONE_PANEL);
    const { page } = host;
    await page.getByRole("switch", { name: "Phone page" }).click();
    await expect(page.getByLabel("Pairing code")).toBeVisible();
    expect(qrTextIn(await page.screenshot())).toBe(ADDRESS);
    await host.screenshot("settings-phone-code-light");

    await page.setViewportSize({ width: 420, height: 900 });
    const code = page.getByRole("img", { name: `QR code for ${ADDRESS}` });
    await code.scrollIntoViewIfNeeded();
    expect(qrTextIn(await page.screenshot())).toBe(ADDRESS);
    expect((await code.boundingBox())?.width).toBeGreaterThanOrEqual(186);
    await host.screenshot("settings-phone-code-narrow");
  });

  test("nothing is shown while the address is checked, and turning it off ends that", async ({
    open,
  }) => {
    const host = await open(scenario("settings", { holdPhoneCheck: true }), PHONE_PANEL);
    const { page } = host;
    const toggle = page.getByRole("switch", { name: "Phone page" });
    await toggle.click();
    const checking = page.getByText("Getting your private address from Tailscale");
    await expect(checking).toBeVisible();
    await expect(page.getByText("Use another private network")).toHaveCount(0);
    await host.screenshot("settings-phone-checking");

    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-checked", "false");
    await expect(checking).toHaveCount(0);

    // Turned on again, the page waits for its own check, not the older one.
    await toggle.click();
    await expect
      .poll(async () => (await host.callsTo("start_phone_pairing")).length)
      .toBe(2);
    await host.finishPhoneCheck();
    // Two frames, so that an answer wrongly taken has been drawn.
    await page.evaluate(
      () =>
        new Promise((drawn) => {
          requestAnimationFrame(() => requestAnimationFrame(drawn));
        }),
    );
    await expect(checking).toBeVisible();
    await host.finishPhoneCheck();
    await expect(page.getByLabel("Pairing code")).toBeVisible();
  });

  for (const [name, problem, title, buttons] of [
    [
      "missing",
      { kind: "tailscale_missing" },
      "Quota needs Tailscale to reach your phone",
      ["Get Tailscale", "Try again"],
    ],
    [
      "disconnected",
      { kind: "tailscale_disconnected" },
      "Tailscale is not connected on this computer",
      ["Try again"],
    ],
    [
      "https",
      { kind: "https_off" },
      "Your Tailscale network needs HTTPS turned on",
      ["Open Tailscale's settings", "Try again"],
    ],
    [
      "permission",
      { kind: "not_permitted" },
      "Tailscale does not let Quota set this up",
      ["Try again", "Copy"],
    ],
    [
      "unusable",
      {
        kind: "no_address",
        reason:
          "This computer's address is public through Tailscale Funnel, so Quota will not use it.",
      },
      "Quota could not get a private address",
      ["Try again"],
    ],
  ] satisfies [string, PhoneProblem, string, string[]][]) {
    test(`what keeps a phone away is said in place of the QR code: ${name}`, async ({
      open,
    }) => {
      const host = await open(
        scenario("settings", { phoneProblems: [problem] }),
        PHONE_PANEL,
      );
      const { page } = host;
      await page.getByRole("switch", { name: "Phone page" }).click();
      const notice = page.getByRole("status").filter({ hasText: title });
      await expect(notice).toBeVisible();
      if (problem.kind === "no_address") {
        await expect(notice).toContainText(problem.reason);
      }
      await expect(notice.getByRole("button")).toHaveText(buttons);
      await expect(page.getByLabel("Pairing code")).toHaveCount(0);
      expect(qrTextIn(await page.screenshot())).toBeNull();
      await host.screenshot(`settings-phone-${name}`);

      await notice.getByRole("button", { name: "Try again" }).click();
      await expect(page.getByLabel("Pairing code")).toHaveText("4071 8256");
    });
  }

  test("each way on names its page or command to the host", async ({ open }) => {
    const host = await open(
      scenario("settings", {
        phonePage: pageOn(),
        phoneProblems: [
          { kind: "tailscale_missing" },
          { kind: "https_off" },
          { kind: "not_permitted" },
        ],
      }),
      PHONE_PANEL,
    );
    const { page } = host;
    await page.getByRole("button", { name: "Pair a phone" }).click();
    await page.getByRole("button", { name: "Get Tailscale" }).click();
    await page.getByRole("button", { name: "Try again" }).click();
    await page.getByRole("button", { name: "Open Tailscale's settings" }).click();
    await page.getByRole("button", { name: "Try again" }).click();
    await expect(page.getByText("sudo tailscale set --operator=$USER")).toBeVisible();
    await page.getByRole("button", { name: "Copy" }).click();
    expect((await host.callsTo("open_tailscale_page")).map((call) => call.args)).toEqual([
      { page: "download" },
      { page: "https_settings" },
    ]);
    expect(await host.callsTo("copy_tailscale_command")).toHaveLength(1);
  });

  test("a page left on that cannot open its port says so", async ({ open }) => {
    const reason = "Another program is using port 47823. Choose another port.";
    const host = await open(
      scenario("settings", { phonePage: pageOn({ state: { kind: "failed", reason } }) }),
      PHONE_PANEL,
    );
    await expect(host.page.getByText(reason)).toBeVisible();
  });

  test("a saved sign-in limit is one row, hidden with the names, and only removed", async ({
    open,
  }) => {
    const limited = pageOn({ tailscale_login: "you@example.com" });
    const host = await open(scenario("settings", { phonePage: limited }), PHONE_PANEL);
    const { page } = host;
    await expect(page.getByText("Limited to you@example.com")).toBeVisible();
    await host.screenshot("settings-phone-limit");

    await page.getByRole("button", { name: "Privacy" }).click();
    await page.getByRole("switch", { name: "Hide account names" }).click();
    await page.getByRole("button", { name: "Phone", exact: true }).click();
    await expect(page.getByText("Limited to ••••••••")).toBeVisible();
    expect(await page.content()).not.toContain("you@example.com");
    await host.screenshot("settings-phone-limit-hidden");

    await page.getByRole("button", { name: "Remove limit" }).click();
    await expect(page.getByRole("dialog")).toContainText(
      "Others on your Tailscale network could then open the page that asks for a code.",
    );
    await host.screenshot("settings-phone-limit-remove");
    await page.getByRole("dialog").getByRole("button", { name: "Remove" }).click();
    await expect(page.getByText("Limited to")).toHaveCount(0);
    expect(await host.callsTo("remove_phone_login_limit")).toHaveLength(1);
    expect(await host.callsTo("save_phone_page")).toHaveLength(0);
  });

  test("another network's address keeps its port, and a bad port is said", async ({
    open,
  }) => {
    const host = await open(scenario("settings", { phonePage: pageOn() }), PHONE_PANEL);
    const { page } = host;
    const address = page.getByLabel("Address your phone opens");
    const port = page.getByLabel("Port", { exact: true });
    const save = page.getByRole("button", { name: "Save" });
    await expect(address).toBeHidden();
    await page.getByText("Use another private network").click();
    await expect(address).toHaveValue("");

    await address.fill("https://quota.example.com:8444/");
    for (const wrong of ["80", "1023", "65536", "none"]) {
      await port.fill(wrong);
      await save.click();
      await expect(page.getByRole("alert")).toHaveText("Use a port from 1024 to 65535.");
    }
    await host.screenshot("settings-phone-port");
    expect(await host.callsTo("save_phone_page")).toHaveLength(0);
    await port.fill("1024");
    await expect(page.getByRole("alert")).toHaveCount(0);
    await save.click();
    await expect(page.getByLabel("Pairing code")).toBeVisible();
    expect(qrTextIn(await page.screenshot())).toBe("https://quota.example.com:8444/");
    // Tailscale has no part in it.
    await expect(page.getByText("Tailscale must be on")).toHaveCount(0);
    expect((await host.callsTo("save_phone_page")).at(-1)?.args).toMatchObject({
      settings: { port: 1024 },
    });
    await host.screenshot("settings-phone-other-network");
  });

  test("an address the phone page cannot use is said beside the field", async ({
    open,
  }) => {
    const host = await open(
      scenario("settings", {
        phonePage: pageOn(),
        refuse: {
          save_phone_page: {
            kind: "validation_failed",
            context: {
              field: "host_names",
              reason: "Use an address such as quota.example.com.",
            },
          },
        },
      }),
      PHONE_PANEL,
    );
    const { page } = host;
    await page.getByText("Use another private network").click();
    await page.getByLabel("Address your phone opens").fill("not an address!");
    await page.getByRole("button", { name: "Save" }).click();
    await expect(page.getByRole("alert")).toHaveText(
      "Use an address such as quota.example.com.",
    );
    await expect(page.getByLabel("Pairing code")).toHaveCount(0);
  });
});
