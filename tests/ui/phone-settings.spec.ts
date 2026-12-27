/**
 * Settings, Phone: the page is turned on, the person picks which address their
 * phone will open, and that address is shown as a QR code with a one-time code
 * beside it.
 *
 * Intent: the request behind this change. Quota asks where the phone will open
 * the page: the local network address, the Tailscale name or the Tailscale
 * address, each with its port. From its review: it asks before the page answers
 * on every network, shows no QR code for an address that does not answer, does
 * what the switch was last told, and stays usable after a refused save. The host's side
 * is tested in `src-tauri/src/phone` and `tests/e2e/phone.e2e.ts`.
 */
import type { PhonePageStatus } from "../../src/generated/bindings";
import { qrTextIn } from "../support/qr";
import { expect, test } from "./harness";
import { defaultPreferences, PHONE_ADDRESSES, scenario } from "./scenarios";

const [LOCAL, NAME, NUMBER] = PHONE_ADDRESSES;
const PHONE_PANEL = "#/settings/phone";
const QUESTION = "Where will your phone open the page?";

/** A page left on, by this version or an earlier one. */
function pageOn(over: Partial<PhonePageStatus> = {}): PhonePageStatus {
  return {
    settings: { enabled: true, port: 47_823, host_names: [], every_network: true },
    tailscale_login: null,
    state: { kind: "serving" },
    pairing_expires_at: null,
    phones: [],
    ...over,
  };
}

test.describe("the phone settings", () => {
  test("turning the page on asks for the address, shows it as a QR code, and pairs a phone", async ({
    open,
  }) => {
    const host = await open(scenario("settings"), PHONE_PANEL);
    const { page } = host;
    const toggle = page.getByRole("switch", { name: "Phone page" });
    // Off by default, and nothing to pair or fill in while it is.
    await expect(toggle).toHaveAttribute("aria-checked", "false");
    await expect(page.getByRole("button", { name: "Pair a phone" })).toHaveCount(0);
    await expect(page.getByText("Use another address or port")).toHaveCount(0);
    await host.screenshot("settings-phone-off");

    await toggle.click();
    const choices = page.getByRole("group", { name: QUESTION }).getByRole("radio");
    await expect(choices).toHaveCount(3);
    for (const choice of await choices.all()) {
      await expect(choice).not.toBeChecked();
    }
    // Nothing to scan, and no code spent, before the person has picked.
    expect(qrTextIn(await page.screenshot())).toBeNull();
    expect(await host.callsTo("start_phone_pairing")).toHaveLength(0);
    // The answer comes before any other computer can reach the page.
    const saved = async (): Promise<unknown[]> =>
      (await host.callsTo("save_phone_page")).map(({ args }) => args);
    const asked = { enabled: true, port: 47_823, host_names: [] };
    expect(await saved()).toEqual([{ settings: { ...asked, every_network: false } }]);
    await expect(
      page.getByText("Only this computer can open the page now."),
    ).toBeVisible();
    await host.screenshot("settings-phone-where");

    const code = page.getByLabel("Pairing code");
    for (const [name, address] of [
      ["Local network", LOCAL],
      ["Tailscale name", NAME],
      ["Tailscale address", NUMBER],
    ] as const) {
      await page.getByRole("radio", { name }).click();
      await expect(code).toHaveText("4071 8256");
      const picture = page.getByRole("img", { name: `QR code for ${address.url}` });
      // Whole and on screen by itself: nobody has to find it.
      await expect(picture).toBeInViewport({ ratio: 1 });
      // The picture holds the address and nothing else: not the code.
      expect(qrTextIn(await page.screenshot())).toBe(address.url);
    }
    await expect(page.getByText("Only this computer can open the page now.")).toHaveCount(
      0,
    );
    // Opened once, at the first pick.
    expect(await saved()).toEqual([
      { settings: { ...asked, every_network: false } },
      { settings: { ...asked, every_network: true } },
    ]);
    // Another address keeps the code already on screen.
    expect(await host.callsTo("start_phone_pairing")).toHaveLength(1);
    await expect(page.getByText("Works once, for 10 more minutes.")).toBeVisible();
    await page.getByRole("radio", { name: "Local network" }).click();
    await host.screenshot("settings-phone-code");
    await host.screenshotFull("settings-phone-code");

    await host.redeemPhoneCode();
    await expect(code).toHaveCount(0);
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
    const host = await open(
      scenario("settings", { preferences: light, phonePage: pageOn() }),
      PHONE_PANEL,
    );
    const { page } = host;
    await page.getByRole("button", { name: "Pair a phone" }).click();
    await page.getByRole("radio", { name: "Tailscale name" }).click();
    const code = page.getByRole("img", { name: `QR code for ${NAME.url}` });
    await code.scrollIntoViewIfNeeded();
    expect(qrTextIn(await page.screenshot())).toBe(NAME.url);
    await host.screenshot("settings-phone-code-light");

    await page.setViewportSize({ width: 420, height: 900 });
    await code.scrollIntoViewIfNeeded();
    expect(qrTextIn(await page.screenshot())).toBe(NAME.url);
    expect((await code.boundingBox())?.width).toBeGreaterThanOrEqual(186);
    await host.screenshot("settings-phone-code-narrow");
  });

  test("turning the page off while it looks for addresses ends that look", async ({
    open,
  }) => {
    const host = await open(
      scenario("settings", { hold: ["phone_addresses"] }),
      PHONE_PANEL,
    );
    const { page } = host;
    const toggle = page.getByRole("switch", { name: "Phone page" });
    await toggle.click();
    const looking = page.getByText("Finding this computer's addresses");
    await expect(looking).toBeVisible();
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-checked", "false");
    await expect(looking).toHaveCount(0);

    // Turned on again, the panel waits for its own look, not the older one.
    await toggle.click();
    await expect.poll(async () => (await host.callsTo("phone_addresses")).length).toBe(2);
    await host.release("phone_addresses");
    // Two frames, so that an answer wrongly taken has been drawn.
    await page.evaluate(
      () =>
        new Promise((drawn) => {
          requestAnimationFrame(() => requestAnimationFrame(drawn));
        }),
    );
    await expect(looking).toBeVisible();
    await host.release("phone_addresses");
    await expect(page.getByRole("group", { name: QUESTION })).toBeVisible();
  });

  test("turning the page off while a pick opens it leaves it off, with nothing to scan", async ({
    open,
  }) => {
    const host = await open(
      scenario("settings", { hold: ["save_phone_page"] }),
      PHONE_PANEL,
    );
    const { page } = host;
    const saves = async (): Promise<number> =>
      (await host.callsTo("save_phone_page")).length;
    const toggle = page.getByRole("switch", { name: "Phone page" });
    await toggle.click();
    await expect.poll(saves).toBe(1);
    await host.release("save_phone_page");
    await page.getByRole("radio", { name: "Local network" }).click();
    await expect.poll(saves).toBe(2);

    await toggle.click();
    await host.release("save_phone_page");
    await expect.poll(saves).toBe(3);
    await host.release("save_phone_page");
    await expect(toggle).toHaveAttribute("aria-checked", "false");
    await expect(page.getByRole("group", { name: QUESTION })).toHaveCount(0);
    expect((await host.callsTo("save_phone_page")).at(-1)?.args).toMatchObject({
      // The pick is kept, so that turning the page on again does not ask twice.
      settings: { enabled: false, every_network: true },
    });
    expect(await host.callsTo("start_phone_pairing")).toHaveLength(0);
  });

  test("an address the page does not answer at gets no QR code and a way on", async ({
    open,
  }) => {
    const host = await open(
      scenario("settings", {
        phonePage: pageOn(),
        phoneAddresses: [[LOCAL, NAME], [NAME]],
        phoneSilentAt: [LOCAL.url],
      }),
      PHONE_PANEL,
    );
    const { page } = host;
    await page.getByRole("button", { name: "Pair a phone" }).click();
    await page.getByRole("radio", { name: "Tailscale name" }).click();
    await expect(page.getByLabel("Pairing code")).toBeVisible();
    // The code on screen would work, and this address would not.
    await page.getByRole("radio", { name: "Local network" }).click();
    await expect(page.getByText("Quota does not answer at this address")).toBeVisible();
    await expect(page.getByRole("img", { name: /^QR code/ })).toHaveCount(0);
    await expect(page.getByLabel("Pairing code")).toHaveCount(0);
    expect(await host.callsTo("cancel_phone_pairing")).toHaveLength(1);
    // The host tells a computer's own address from a typed one by its kind.
    const asked = await host.callsTo("phone_address_answers");
    expect(asked.map(({ args }) => args)).toEqual(
      [NAME, LOCAL].map(({ kind, url }) => ({ kind, url })),
    );
    await host.screenshot("settings-phone-silent");

    await page.getByRole("button", { name: "Try again" }).click();
    await page.getByRole("radio", { name: "Tailscale name" }).click();
    await expect(
      page.getByRole("img", { name: `QR code for ${NAME.url}` }),
    ).toBeVisible();
  });

  test("a computer on no network says so, and trying again finds one", async ({
    open,
  }) => {
    const host = await open(
      scenario("settings", { phonePage: pageOn(), phoneAddresses: [[], [LOCAL]] }),
      PHONE_PANEL,
    );
    const { page } = host;
    await page.getByRole("button", { name: "Pair a phone" }).click();
    await expect(page.getByText("This computer is not on a network")).toBeVisible();
    await host.screenshot("settings-phone-no-network");
    await page.getByRole("button", { name: "Try again" }).click();
    await expect(page.getByRole("radio")).toHaveCount(1);
  });

  test("a page left on that cannot open its port says so", async ({ open }) => {
    const reason = "Another program is using port 47823. Choose another port.";
    const host = await open(
      scenario("settings", { phonePage: pageOn({ state: { kind: "failed", reason } }) }),
      PHONE_PANEL,
    );
    await expect(host.page.getByText(reason)).toBeVisible();
    await expect(host.page.getByRole("button", { name: "Pair a phone" })).toHaveCount(0);
    await host.screenshot("settings-phone-failed");
  });

  test("a saved sign-in limit is one row, hidden with the names, and only removed", async ({
    open,
  }) => {
    const limited = pageOn({ tailscale_login: "you@example.com" });
    const host = await open(scenario("settings", { phonePage: limited }), PHONE_PANEL);
    const { page } = host;
    await expect(page.getByText("Limited to you@example.com")).toBeVisible();
    // No phone could meet the limit at the computer's own addresses.
    await page.getByRole("button", { name: "Pair a phone" }).click();
    await expect(page.getByText("The limit needs your own address")).toBeVisible();
    await host.screenshot("settings-phone-limit");

    await page.getByRole("button", { name: "Privacy" }).click();
    await page.getByRole("switch", { name: "Hide account names" }).click();
    await page.getByRole("button", { name: "Phone", exact: true }).click();
    await expect(page.getByText("Limited to ••••••••")).toBeVisible();
    expect(await page.content()).not.toContain("you@example.com");

    await page.getByRole("button", { name: "Remove limit" }).click();
    await host.screenshot("settings-phone-limit-remove");
    await page.getByRole("dialog").getByRole("button", { name: "Remove" }).click();
    await expect(page.getByText("Limited to")).toHaveCount(0);
    expect(await host.callsTo("remove_phone_login_limit")).toHaveLength(1);
    expect(await host.callsTo("save_phone_page")).toHaveLength(0);
    await page.getByRole("button", { name: "Pair a phone" }).click();
    await expect(page.getByRole("radio")).toHaveCount(3);
  });

  test("a limited page offers its own address as the way through Tailscale Serve", async ({
    open,
  }) => {
    const settings = {
      enabled: true,
      port: 47_823,
      host_names: ["my-computer.example.ts.net"],
      every_network: false,
    };
    const limited = pageOn({ settings, tailscale_login: "you@example.com" });
    const host = await open(scenario("settings", { phonePage: limited }), PHONE_PANEL);
    const { page } = host;
    await page.getByRole("button", { name: "Pair a phone" }).click();
    await expect(page.getByRole("radio")).toHaveCount(1);
    await expect(
      page.getByText("Opens only through Tailscale Serve on this computer"),
    ).toBeVisible();
    await page.getByRole("radio", { name: "Your own address" }).click();
    await expect(page.getByLabel("Pairing code")).toHaveText("4071 8256");
    // The proxy is on this computer, so no other network needs to be let in.
    expect(await host.callsTo("save_phone_page")).toHaveLength(0);
    await host.screenshot("settings-phone-limit-own-address");
  });

  test("a page an earlier version left on asks before it answers on every network", async ({
    open,
  }) => {
    const settings = {
      enabled: true,
      port: 48_000,
      host_names: ["my-computer.example.ts.net"],
      every_network: false,
    };
    const host = await open(
      scenario("settings", { phonePage: pageOn({ settings }) }),
      PHONE_PANEL,
    );
    const { page } = host;
    await page.getByRole("button", { name: "Pair a phone" }).click();
    await page.getByRole("radio", { name: "Your own address" }).click();
    await expect(page.getByLabel("Pairing code")).toBeVisible();
    expect(await host.callsTo("save_phone_page")).toHaveLength(0);
    await host.screenshot("settings-phone-upgraded");

    await page.getByRole("radio", { name: "Local network" }).click();
    await expect.poll(async () => (await host.callsTo("save_phone_page")).length).toBe(1);
    expect((await host.callsTo("save_phone_page"))[0]?.args).toEqual({
      settings: { ...settings, every_network: true },
    });
    // Opening the page withdrew the first code, so it asks for one that works.
    await expect
      .poll(async () => (await host.callsTo("start_phone_pairing")).length)
      .toBe(2);
    await expect(page.getByLabel("Pairing code")).toBeVisible();
  });

  test("a page that a pick leaves down shows no QR code and a way on", async ({
    open,
  }) => {
    const reason = "Another program is using port 47823. Choose another port.";
    const settings = {
      ...pageOn().settings,
      host_names: ["my-computer.example.ts.net"],
      every_network: false,
    };
    const host = await open(
      scenario("settings", {
        phonePage: pageOn({ settings }),
        phoneDownAfterSave: reason,
      }),
      PHONE_PANEL,
    );
    const { page } = host;
    await page.getByRole("button", { name: "Pair a phone" }).click();
    await page.getByRole("radio", { name: "Your own address" }).click();
    await expect(page.getByRole("img", { name: /^QR code/ })).toBeVisible();
    await page.getByRole("radio", { name: "Local network" }).click();
    await expect(page.getByText(reason)).toBeVisible();
    await expect(page.getByRole("img", { name: /^QR code/ })).toHaveCount(0);
    await expect(page.getByLabel("Pairing code")).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Try again" })).toBeVisible();
  });

  test("a port that is taken is said beside Save, and the page stays", async ({
    open,
  }) => {
    const reason = "Another program is using port 48000. Choose another port.";
    const refused = { field: "port", reason };
    const host = await open(
      scenario("settings", {
        phonePage: pageOn(),
        refuse: { save_phone_page: { kind: "validation_failed", context: refused } },
      }),
      PHONE_PANEL,
    );
    const { page } = host;
    await page.getByText("Use another address or port").click();
    await page.getByLabel("Port", { exact: true }).fill("48000");
    const save = page.getByRole("button", { name: "Save" });
    await save.click();
    await expect(page.getByRole("alert")).toHaveText(reason);
    await expect(page.getByRole("alert")).toBeInViewport({ ratio: 1 });
    await expect(save).toBeInViewport({ ratio: 1 });
    await expect(page.getByRole("button", { name: "Pair a phone" })).toBeVisible();
    await host.screenshot("settings-phone-port-taken");
  });

  test("networks of one kind are told apart by their connection", async ({ open }) => {
    const vpn = {
      kind: "local_network",
      connection: "Office VPN",
      url: "http://10.8.0.2:47823/",
    } as const;
    const host = await open(
      scenario("settings", { phonePage: pageOn(), phoneAddresses: [[vpn, LOCAL]] }),
      PHONE_PANEL,
    );
    const { page } = host;
    await page.getByRole("button", { name: "Pair a phone" }).click();
    await page.getByRole("radio", { name: "Local network (Wi-Fi)" }).click();
    await expect(
      page.getByRole("img", { name: `QR code for ${LOCAL.url}` }),
    ).toBeVisible();
    await expect(
      page.getByRole("radio", { name: "Local network (Office VPN)" }),
    ).toBeVisible();
    await host.screenshot("settings-phone-networks");
  });

  for (const [waiting, picks] of [
    ["phone_addresses", false],
    ["start_phone_pairing", true],
  ] as const) {
    test(`a refused save while ${waiting} is answered leaves a way on`, async ({
      open,
    }) => {
      const reason = "Use an address such as https://quota.example.com.";
      const refused = { field: "host_names", reason };
      const host = await open(
        scenario("settings", {
          phonePage: pageOn(),
          hold: [waiting],
          refuse: { save_phone_page: { kind: "validation_failed", context: refused } },
        }),
        PHONE_PANEL,
      );
      const { page } = host;
      await page.getByRole("button", { name: "Pair a phone" }).click();
      const local = page.getByRole("radio", { name: "Local network" });
      if (picks) {
        await local.click();
      }
      await expect.poll(async () => (await host.callsTo(waiting)).length).toBe(1);
      await page.getByText("Use another address or port").click();
      await page.getByLabel("Address your phone opens").fill("not an address!");
      await page.getByRole("button", { name: "Save" }).click();
      await expect(page.getByRole("alert")).toHaveText(reason);

      // The same control starts it again, and its answer is taken.
      if (picks) {
        await expect(local).not.toBeChecked();
        await local.click();
      } else {
        await page.getByRole("button", { name: "Pair a phone" }).click();
      }
      await expect.poll(async () => (await host.callsTo(waiting)).length).toBe(2);
      await host.release(waiting);
      await host.release(waiting);
      await expect(picks ? page.getByLabel("Pairing code") : local).toBeVisible();
    });
  }

  test("a typed address joins the list with its port, and a bad port is said", async ({
    open,
  }) => {
    const host = await open(scenario("settings", { phonePage: pageOn() }), PHONE_PANEL);
    const { page } = host;
    const address = page.getByLabel("Address your phone opens");
    const port = page.getByLabel("Port", { exact: true });
    const save = page.getByRole("button", { name: "Save" });
    await expect(address).toBeHidden();
    await page.getByText("Use another address or port").click();
    await expect(address).toHaveValue("");

    await address.fill("https://quota.example.com:8444/");
    for (const wrong of ["80", "1023", "65536", "none"]) {
      await port.fill(wrong);
      await save.click();
      await expect(page.getByRole("alert")).toHaveText("Use a port from 1024 to 65535.");
      await expect(page.getByRole("alert")).toBeInViewport({ ratio: 1 });
      await expect(save).toBeInViewport({ ratio: 1 });
    }
    await host.screenshot("settings-phone-port");
    expect(await host.callsTo("save_phone_page")).toHaveLength(0);
    await port.fill("1024");
    await expect(page.getByRole("alert")).toHaveCount(0);
    await save.click();
    await page.getByRole("radio", { name: "Your own address" }).click();
    const picture = page.getByRole("img", { name: /^QR code/ });
    await picture.scrollIntoViewIfNeeded();
    expect(qrTextIn(await page.screenshot())).toBe("https://quota.example.com:8444/");
    expect((await host.callsTo("save_phone_page")).at(-1)?.args).toMatchObject({
      settings: { port: 1024 },
    });
    await host.screenshot("settings-phone-own-address");
  });

  test("an address the phone page cannot use is said beside the field", async ({
    open,
  }) => {
    const reason = "Use an address such as https://quota.example.com.";
    const host = await open(
      scenario("settings", {
        phonePage: pageOn(),
        refuse: {
          save_phone_page: {
            kind: "validation_failed",
            context: { field: "host_names", reason },
          },
        },
      }),
      PHONE_PANEL,
    );
    const { page } = host;
    await page.getByText("Use another address or port").click();
    await page.getByLabel("Address your phone opens").fill("not an address!");
    await page.getByRole("button", { name: "Save" }).click();
    await expect(page.getByRole("alert")).toHaveText(reason);
    await expect(page.getByRole("radio")).toHaveCount(0);
  });
});
