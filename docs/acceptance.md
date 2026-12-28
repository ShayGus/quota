# Acceptance mapping

Which layer implements each specified acceptance case, and where its evidence lives.
`not implemented` means there is no source implementation. A source implementation does
not prove native runtime behaviour. This file records evidence; it does not claim that
every case passes.

Layers named below: `domain` (`src-tauri/crates/quota-domain`), `core`
(`src-tauri/crates/quota-core`), `providers` (`src-tauri/crates/quota-providers`),
`persistence` (`src-tauri/crates/quota-persistence`), `contracts`
(`src-tauri/crates/quota-contracts`), `host` (`src-tauri`), `ui` (`src`).

The recorded local evidence covers compilation, strict linting, tests, and a WSLg launch
on 2026-10-01 showing ten fictional sample accounts with 19 readings. The Tauri native
build dependencies were installed for that run, and the window used software rendering.
This smoke check does not establish live-provider, tray, notification, or packaged-runtime
acceptance. Windows and macOS runs, Windows installers, Linux packaging, and the 72-hour
ten-account soak remain unverified. CI installs the Linux dependencies on a clean runner.

A Windows 11 development build was exercised on 2 October 2026 with one live Claude
account, through the inspection plugin and real mouse and keyboard input. It confirmed the
popover and settings layouts against the approved wireframe, header dragging, pin and
unpin, Escape, close-to-tray, the tray icon, tooltip, and its Settings / Show App / Exit
menu, single-instance activation, and the launch-at-login item in the Windows Run key.
[The UI fidelity record](ui-fidelity/README.md#live-verification) owns that evidence. It
is a development build, not a packaged installer.

## AC-01 to AC-14: normalisation and presentation

| ID    | Layer      | Evidence                                                                                            | Status                                                                |
| ----- | ---------- | --------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------- |
| AC-01 | domain     | `percent::Percent::from_used_percent`; unit tests in `src-tauri/crates/quota-domain/src/percent.rs` | implemented                                                           |
| AC-02 | domain     | `quota::window` window semantics; independent windows carry independent measurements                | implemented                                                           |
| AC-03 | domain     | `quota::window::QuotaCategory`; a missing category is absent, never synthesised                     | implemented                                                           |
| AC-04 | domain     | `quota::measurement::UnavailableReason`; a missing field becomes an unavailable measurement         | implemented                                                           |
| AC-05 | domain     | `quota::money::MoneyMeasurement`; extra spend is a distinct role, not an included allowance         | implemented                                                           |
| AC-06 | domain     | `quota::measurement::QuantityMeasurement`; a bare amount has no denominator and no percentage       | implemented                                                           |
| AC-07 | domain     | `quota::window::Enforcement`; unlimited is its own state                                            | implemented                                                           |
| AC-08 | domain     | `Percent::is_just_above_zero`                                                                       | implemented                                                           |
| AC-09 | domain     | `quota::window` not-entitled state; no division by a zero limit                                     | implemented                                                           |
| AC-10 | domain     | `Percent` keeps the original evidence; `arc_fraction` clamps only the drawn arc                     | implemented                                                           |
| AC-11 | core, host | Shared supervised polling with bounded concurrency; core tests and host worker source               | source and local launch exist; sustained native scheduling unverified |
| AC-12 | domain     | one window per scope, so one limit can replenish alone                                              | implemented                                                           |
| AC-13 | domain     | `quota::window::BoundaryKind` distinguishes a partial replenishment from a reset                    | implemented                                                           |
| AC-14 | providers  | Codex, Claude, and OpenCode Go decoder mappings and provider tests                                  | implemented                                                           |

## AC-45 to AC-61: UI and windowing

| ID             | Layer    | Evidence                                                | Status                                                                             |
| -------------- | -------- | ------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| AC-45 to AC-61 | ui, host | `src` renderer and `src-tauri/src/platform` window code | source implemented; Windows development build checked; packaged runtime unverified |

## AC-62 to AC-71: multi-account and scheduling

| ID             | Layer    | Evidence                                                                       | Status                                        |
| -------------- | -------- | ------------------------------------------------------------------------------ | --------------------------------------------- |
| AC-62          | core     | `accounts::AccountRegistry` holds one entry per connection                     | implemented                                   |
| AC-63          | core     | connection generation is stored beside each binding and compared on completion | implemented                                   |
| AC-64          | core     | `AccountRegistry` refuses a second binding for a verified principal            | implemented                                   |
| AC-65          | domain   | `QuotaPoolId` is a separate identity from the account                          | implemented                                   |
| AC-66          | core     | per-connection failure state; siblings are unaffected                          | implemented                                   |
| AC-67          | core     | `scheduler::ReadBudget` is shared scope state                                  | implemented                                   |
| AC-68 to AC-71 | ui, host | Text scaling, topmost control, and one shared supervisor in source             | source implemented; native runtime unverified |

## AC-75 to AC-84: scaffold, gates, and IPC

| ID           | Layer             | Evidence                                                                                               | Status                                                |
| ------------ | ----------------- | ------------------------------------------------------------------------------------------------------ | ----------------------------------------------------- |
| AC-75        | xtask             | `cargo xtask check-architecture` checks inherited edition, Rust version, publish flag, and lint policy | implemented                                           |
| AC-76        | CI                | `.github/workflows/ci.yml` `rust` job runs clippy with `-D warnings` on the pinned toolchain           | implemented                                           |
| AC-77        | xtask             | the same gate fails on a file over 400 code lines and on a forbidden dependency edge                   | implemented                                           |
| AC-78        | docs              | `docs/dependencies.md` records resolved versions and how each was verified                             | implemented                                           |
| AC-79        | docs, xtask       | `=2.0.0-rc.25` pins both release candidates; a mismatch fails the build, not a check                   | partially: the pin is in place; no update test exists |
| AC-80        | xtask, ui         | `cargo xtask bindings --check`; current Rust commands and events are mirrored                          | implemented                                           |
| AC-81        | xtask, ui         | `check-architecture` scans raw IPC calls and duplicate models in the renderer                          | implemented                                           |
| AC-82        | domain, contracts | validated constructors plus Serde round-trip tests                                                     | implemented                                           |
| AC-83, AC-84 | ui                | snapshot revision handling and subscription tests in the renderer                                      | implemented                                           |

## AC-92 to AC-100: persistence

| ID              | Layer       | Evidence                                                                  | Status                                                                         |
| --------------- | ----------- | ------------------------------------------------------------------------- | ------------------------------------------------------------------------------ |
| AC-92 to AC-100 | persistence | Typed Store codec, SQLite repositories, migrations, and persistence tests | storage tests and local launch exist; native persistence acceptance unverified |

## AC-105 to AC-111: hardening

| ID             | Layer           | Evidence                                                                                                                            | Status                                                                        |
| -------------- | --------------- | ----------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------- |
| AC-105         | domain          | private fields with validating constructors on every identifier and measurement; deserialisation goes through the constructor       | implemented                                                                   |
| AC-106         | core, xtask     | no process environment mutation; the architecture gate rejects the pattern when it appears                                          | implemented; core tests run locally                                           |
| AC-107         | CI, clippy.toml | `unfulfilled_lint_expectations = "warn"` with `-D warnings`; `clippy.toml` allows panic and expect only in recognised test contexts | implemented                                                                   |
| AC-108         | CI              | `[profile.release] panic = "unwind"` in the root manifest                                                                           | partially: the profile is set; the desktop release profile has not been built |
| AC-109         | xtask           | `cargo xtask check-release` rejects a test-only feature in the default set                                                          | implemented                                                                   |
| AC-110, AC-111 | ui              | strict TypeScript projects and the typed lint configuration                                                                         | implemented; typecheck and lint pass locally                                  |

## AC-112 to AC-142

| ID               | Layer           | Evidence                                                                                  | Status                                                                     |
| ---------------- | --------------- | ----------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| AC-112           | contracts, ui   | exhaustive typed unions and renderer matches                                              | implemented in source; native runtime unverified                           |
| AC-113           | domain, ui      | nullish handling that preserves a real zero                                               | implemented; renderer tests run locally                                    |
| AC-114           | xtask           | `bindings --check` after an exporter upgrade                                              | not implemented: no exporter upgrade test exists                           |
| AC-115 to AC-130 | ui, host        | renderer lifecycle, React Strict Mode, ACL, CSP, and navigation                           | source implemented; native runtime unverified                              |
| AC-131, AC-132   | persistence     | pooled connection settings and the linked SQLite version                                  | partially: pool settings are tested; no packaged artifact exists           |
| AC-133, AC-134   | persistence     | crash, checkpoint, and backup recovery                                                    | partially: Store recovery tests exist; SQLite crash recovery is unverified |
| AC-135           | core, host      | reconciled non-idempotent mutation and connection-generation checks                       | source and core tests exist; native runtime unverified                     |
| AC-136, AC-137   | host, CI        | native WebDriver lane and shipping-artifact inspection                                    | not implemented: neither the driver lane nor the artifact exists           |
| AC-138           | domain          | property tests in `src-tauri/crates/quota-domain/tests/ranking.rs` reject shared globals  | implemented                                                                |
| AC-139           | persistence     | SQLx offline metadata drift                                                               | not implemented: no query metadata yet                                     |
| AC-140           | docs            | `CONTRIBUTING.md` documents one clean-checkout path and the exact commands                | implemented                                                                |
| AC-141           | CI              | `.github/workflows/` pins every action to a commit SHA and asks for read-only permissions | implemented                                                                |
| AC-142           | release process | release evidence bundle                                                                   | not implemented: no release has been cut                                   |

## Phone page

The page is an addition of 27 December 2026 and has no case in the original numbering.
Tailscale is a stand-in in every test below; the real one is checked by hand.

| Case                                                                                                           | Layer    | Evidence                                                                                                                                                    | Status      |
| -------------------------------------------------------------------------------------------------------------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------- |
| Off by default; nothing listens until it is turned on                                                          | host     | `src-tauri/src/phone/tests.rs`; `tests/e2e/phone.e2e.ts`                                                                                                    | implemented |
| It answers on every private network once an address is picked, not before, and lists each with its port        | host     | `src-tauri/src/phone/reach_tests.rs`; `tests/e2e/phone.e2e.ts` asks the address in the QR code                                                              | implemented |
| An unpaired browser, a wrong, used or expired code and a removed phone are refused                             | host     | `src-tauri/src/phone/tests.rs`, over real connections and a real database                                                                                   | implemented |
| A forged header without a cookie, any host but its own and another Tailscale sign-in are refused               | host     | `src-tauri/src/phone/tests.rs`; `src-tauri/src/phone/reach_tests.rs`                                                                                        | implemented |
| A phone is sent no identity, and no name while names are hidden                                                | host     | `src-tauri/src/phone/payload_tests.rs`; `tests/e2e/phone.e2e.ts`                                                                                            | implemented |
| Neither the code nor a phone's key is stored                                                                   | host     | `src-tauri/src/phone/tests.rs` searches the database's files                                                                                                | implemented |
| A public address of the computer is always refused                                                             | host     | `src-tauri/src/phone/reach_tests.rs`                                                                                                                        | implemented |
| A port another program has on one network counts as taken                                                      | host     | `src-tauri/src/phone/reach_tests.rs`                                                                                                                        | implemented |
| A change of the settings, or a move that fails, leaves the page open to the phones that have it                | host     | `src-tauri/src/phone/tests.rs`; `src-tauri/src/phone/reach_tests.rs`                                                                                        | implemented |
| An address Quota itself does not answer at gets no QR code                                                     | host, ui | `src-tauri/src/phone/reach_tests.rs`; `tests/ui/phone-settings.spec.ts`                                                                                     | implemented |
| Turned off while an address opens it, the page ends off                                                        | ui       | `tests/ui/phone-settings.spec.ts`                                                                                                                           | implemented |
| At an HTTPS address, the last page is kept with its age, and deleted once unpaired                             | ui       | `tests/ui/phone.spec.ts`                                                                                                                                    | implemented |
| It fits one screen from 360 by 640 px up, at 100, 130 and 200% text, with 3 to 20 accounts                     | ui       | `tests/ui/phone-fit.spec.ts`, in the font of Android                                                                                                        | implemented |
| What has no room is counted: the tokens used fold into a row, and accounts move to a next page                 | ui       | `tests/ui/phone-fit.spec.ts`                                                                                                                                | implemented |
| A tap opens an account, a group or the tokens used in full, and the page offers no change                      | ui       | `tests/ui/phone.spec.ts`                                                                                                                                    | implemented |
| A browser reads its manifest and icons, for an install at an HTTPS address                                     | host, ui | `src-tauri/src/phone/tests.rs`; `tests/ui/phone.spec.ts`; `tests/e2e/phone.e2e.ts` asks the built app                                                       | implemented |
| Turning it on asks which address the phone opens; nothing is picked and no code is issued before the answer    | ui       | `tests/ui/phone-settings.spec.ts`; `tests/e2e/phone.e2e.ts`                                                                                                 | implemented |
| The QR code holds the picked address and its port, and nothing else                                            | ui       | `tests/ui/phone-settings.spec.ts`; `tests/e2e/phone.e2e.ts` reads it from a picture of the window                                                           | implemented |
| Tailscale's name and number are offered while it is connected, and only its status is asked for                | host     | `src-tauri/src/phone/addresses_tests.rs`; `tests/e2e/phone.e2e.ts` compares every call made                                                                 | implemented |
| A computer on no network says so in place of the question                                                      | ui       | `tests/ui/phone-settings.spec.ts`                                                                                                                           | implemented |
| A phone pairs and stays paired over plain HTTP                                                                 | host     | `src-tauri/src/phone/reach_tests.rs`; `tests/e2e/phone.e2e.ts`                                                                                              | implemented |
| A saved sign-in limit outlives every save until it is removed, and nobody on the network can claim the sign-in | host, ui | `src-tauri/src/phone/reach_tests.rs`; `tests/ui/phone-settings.spec.ts`; `tests/e2e/phone.e2e.ts`                                                           | implemented |
| A typed address is offered beside the others                                                                   | host, ui | `src-tauri/src/phone/reach_tests.rs`; `tests/ui/phone-settings.spec.ts`; `tests/e2e/phone.e2e.ts`                                                           | implemented |
| A page version 0.1.13 set up stays on this computer until an address is picked, and its proxy still works      | host, ui | `src-tauri/crates/quota-persistence/tests/phone_page.rs`; `src-tauri/src/phone/reach_tests.rs`; `tests/ui/phone-settings.spec.ts`; `tests/e2e/phone.e2e.ts` | implemented |
| A refused save during a look or a code request leaves the controls usable                                      | ui       | `tests/ui/phone-settings.spec.ts`                                                                                                                           | implemented |

## Token counts

Also an addition of 27 December 2026, with no case in the original numbering.

| Case                                                                 | Layer       | Evidence                                                                     | Status       |
| -------------------------------------------------------------------- | ----------- | ---------------------------------------------------------------------------- | ------------ |
| No log is read until it is turned on                                 | host, ui    | `src-tauri/src/tokens/tests.rs`; `tests/e2e/tokens.e2e.ts`                   | implemented  |
| A record in two folders, or read twice, counts once                  | persistence | `src-tauri/crates/quota-persistence/tests/token_counts.rs`                   | implemented  |
| Input, output and cached tokens are read apart from each tool's logs | providers   | `src-tauri/crates/quota-providers/tests/token_logs.rs`, with stand-in logs   | implemented  |
| A missing count is unknown, never zero                               | domain, ui  | `src-tauri/crates/quota-domain/src/tokens_tests.rs`; `tests/tokens.test.tsx` | implemented  |
| Every count says its scope, days and source, and none are added up   | ui          | `tests/tokens.test.tsx`                                                      | implemented  |
| A phone gets the counts without the models                           | host        | `src-tauri/src/phone/payload_tests.rs`                                       | implemented  |
| Counts read from real accounts and real logs                         | live        | not run                                                                      | not verified |

## Cases with no line above

The remaining cases (AC-15 to AC-44, AC-72 to AC-74, AC-85 to AC-91, AC-101 to AC-104)
have no acceptance evidence recorded here. They include live provider credentials,
notification delivery, and the ten-account soak. Existing connector or notification source
does not establish those cases; verification requires the relevant signed-in provider or
long-running packaged desktop run.

## Repository checks

[CONTRIBUTING.md](../CONTRIBUTING.md#3-run-the-checks) owns the check commands. The
workspace checks include the desktop host; no local host exclusion is required.
