# Troubleshooting

Find the message Quota showed, or the symptom, below. Most messages that mention the log
also give its full path;
[Where Quota keeps its data](user-guide.md#where-quota-keeps-its-data) lists it for each
system.

- [Adding an account](#adding-an-account)
- [Google Antigravity](#google-antigravity)
- [Browser sign-in](#browser-sign-in)
- [An account card](#an-account-card)
- [The app](#the-app)
- [Getting help](#getting-help)

## Adding an account

**"The provider did not accept this sign-in, so nothing was added."** The sign-in Quota
read or the key you pasted was refused. Sign in again with the provider's own tool, or
create a new key, then press **Connect** again:

| Provider           | Sign in again with                                               |
| ------------------ | ---------------------------------------------------------------- |
| Codex              | `codex login`                                                    |
| Claude             | `claude`, then sign in to Claude Code                            |
| Cursor             | The Cursor app                                                   |
| Google Antigravity | `agy`, then sign in with your Google account                     |
| OpenCode Go        | A new key from opencode.ai/auth, or `opencode auth login`        |
| OpenRouter         | A new key from openrouter.ai/settings/keys                       |
| Z.ai, MiniMax      | A new key from the provider's console                            |
| Kimi for Coding    | A new key from kimi.com/code/console, or `kimi`, then `/login`   |
| Ollama Cloud       | A new key from ollama.com/settings/keys, or `ollama signin`      |
| Grok, Muse Code    | Start the browser sign-in again, or `grok login` / `muse login`  |
| TypeSafe           | Reconnect, then sign in to the console in the window Quota opens |

**"The provider declined this account, so nothing was added."** The sign-in works, but the
account has no subscription Quota can read, for example an inactive or expired plan.

**The Verify step shows the wrong account.** Quota reads whichever account the provider's
own tool is signed in to. Choose **Not this account**, sign that tool in to the account
you want, and start again. To monitor both, add each with its own sign-in or key.

**"The provider's answer was incomplete or inconsistent, so nothing was added."** The
provider answered without something Quota needs, such as the account's identity. Try
again; if it keeps happening, [report it](#getting-help) with the provider's name and the
lines around the failure in the log.

**"The provider answered in a format this version of Quota cannot read yet."** The
provider changed its answer. Check for a newer Quota version, and
[report it](#getting-help) if you have the latest.

**"The provider reported a temporary failure"** or **"The provider is asking for less
traffic"** Wait a minute and try again. Some providers, Muse Code in particular, limit how
often their usage can be read.

**"The operating system key store is unavailable"** or **"refused to keep the
credential"** Quota keeps API keys and browser sign-ins in the system credential store. On
Linux, make sure a keyring service (GNOME Keyring or KWallet) is installed and unlocked,
then try again. On Windows and macOS, signing out and back in usually clears it.

**The provider does not finish in time** ("did not finish discovering the account" or
"verifying the quota in time") Check your internet connection and try again. Nothing was
added.

## Google Antigravity

Quota reads these limits by running Google's own program, `agy`.

**"Quota did not find the agy program on this computer."** Install Antigravity CLI from
[antigravity.google/cli](https://antigravity.google/cli). Quota looks on `PATH`, then in
the installer's own folder: `%LOCALAPPDATA%\agy\bin` in Windows, `~/.local/bin` elsewhere.
A copy inside WSL is not found by Quota in Windows; install the Windows one as well. If
you installed it while Quota was running and it is on `PATH` only, restart Quota.

**"The agy program on this computer is too old for Quota."** Run `agy update`. Quota needs
version 1.5.22, the first whose usage report it can read.

**"The agy program is not signed in."** Run `agy` in a terminal and sign in.

**"The agy program did not answer in time."** Quota waits 25 seconds, then stops it. Try
again; if it keeps happening, run `agy usage` in a terminal to see what it says.

**The card says Reconnect.** The program was removed, is too old, or was signed out. Put
it right as above, then reconnect; Quota also tries again by itself.

**The card says Check failed.** The program answered too slowly or in a form this version
of Quota cannot read. The last reading stays, with its time. The log names the cause.

**The card shows another account's limits.** Quota reads whichever account `agy` is signed
in to, and the program does not say which that is. Sign in to the right one with `agy`.

## Browser sign-in

These apply to Grok and Muse Code.

**The browser did not open.** After ten seconds Quota shows the address and the code. Open
the address yourself, enter the code if asked, and approve. Quota keeps waiting.

**I approved, but the browser page just says I can close it.** That is expected. Nothing
comes back to the browser; Quota notices the approval by itself within a few seconds and
moves to **Verify**. Switch back to the Quota settings window.

**"The sign-in code expired before it was entered."** Codes last a few minutes. Press
**Connect** again for a new one.

**"The sign-in was declined on the provider's page."** The sign-in was refused or
cancelled on the provider's page. Start again if that was a mistake.

**"The provider did not answer the sign-in in time."** Try again; if the browser page
never loads, check that the provider's site is reachable.

## Website sign-in

These apply to TypeSafe.

**"The provider refused requests from Quota as automated"** TypeSafe put a bot check in
front of Quota's requests. Quota never tries to pass one, so nothing was added. Try again
later; if it keeps happening, [report it](#getting-help).

**"The sign-in window was closed before Quota found a finished sign-in in it."** The
TypeSafe window was closed before the console had loaded. Press **Sign in to TypeSafe**
again, sign in until the console shows, then close the window.

**The TypeSafe card says Reconnect.** The console session ended. Choose **Reconnect**: the
same Chrome or Edge window opens, usually still signed in. Close it once the console
shows.

**Google says "This browser or app may not be secure".** Quota found no Chrome or Edge, so
it opened its own window, where Google refuses to sign in. Install Chrome or Edge, or sign
in to TypeSafe another way, then press **Sign in to TypeSafe** again.

**A Chrome window opened that I did not ask for.** That is the TypeSafe sign-in, in a
profile of Quota's own. Close it once you are signed in; your usual Chrome and its tabs
are untouched.

**"The provider answered in a format this version of Quota cannot read yet."** TypeSafe
changed its website. Check for a newer Quota version.

## An account card

**The card says Reconnect.** The sign-in expired or was refused. Sign in again with the
provider's own tool (see the table above), then choose **Reconnect** on the card or in
**Settings → Accounts**. For an API key that was revoked, **Disconnect** the account and
add it again with a new key.

**The Claude card says Reconnect after a break.** Claude Code's sign-in lasts 8 hours and
only Claude Code renews it, while you use it. Open Claude Code once: Quota notices the
renewed sign-in within seconds and the card recovers by itself, with no need to press
**Reconnect**. To skip even that, turn on **Renew the Claude Code sign-in** in **Settings
→ Privacy**: Quota then starts Claude Code briefly in the background, without a window,
whenever the sign-in runs out. It sends no prompt and uses none of your plan. Every few
weeks the sign-in itself ends, and only signing in to Claude Code again fixes that.

**The readings do not change when I press refresh.** Each provider has a minimum time
between checks, and Quota waits longer when a provider asks it to slow down. The message
after refresh says when the account can next be checked. Also check that **Settings →
General → Pause monitoring** is off and the account's switch in **Settings → Accounts** is
on.

**Rate limited, Offline or Check failed** Quota retries by itself, waiting longer after
each failure. If an account stays in **Check failed**, look in the log for the provider's
name and [report it](#getting-help).

**Partially reported** The provider left out a window it normally reports. It usually
clears at the next reading.

**A window I expect is missing.** Quota shows only the windows the provider reports. Muse
Code, for example, reports no usage while its 5-hour window is idle, so the card can be
empty until you use it.

**Stale** The last reading is old: monitoring is paused, the account is waiting on a
provider's minimum interval or backoff, or the computer was offline or asleep.

## The phone page

**The phone cannot open the page.** Check, in this order:

1. The phone is where the address you picked works: on the same network for **Local
   network**, or with Tailscale on for the two Tailscale addresses. A guest Wi-Fi often
   keeps devices apart.
2. The computer's firewall lets Quota in. Windows may ask the first time; allow **private
   networks**. On Linux, allow the port shown in the address.
3. The computer's local address has not changed since you scanned it. Choose **Pair a
   phone** and scan again, or use the Tailscale name, which stays the same.

**Several local networks are listed.** Your computer is on more than one, a VPN or a
virtual machine's among them. Pick the one with the name of the connection your phone
shares, such as **Wi-Fi**.

**A Tailscale address is not offered.** Quota did not find Tailscale, or it is not
connected on this computer. Connect it and choose **Pair a phone** again. The name also
needs MagicDNS, which is on unless your network turned it off.

**"This computer is not on a network."** Quota found no address a phone could open.
Connect to Wi-Fi, a cable or Tailscale, then choose **Try again**.

**"Quota does not answer at this address", in Settings.** Quota tries an address before it
shows a QR code for it. Your computer has probably left that network or disconnected from
Tailscale since the addresses were listed. Choose **Try again** to list them anew.

**"Quota does not answer at this address", on the phone.** You opened the page by a name
or number that is not this computer's own, or that it no longer has. Choose **Pair a
phone** and scan the QR code, or enter the name under **Settings → Phone → Use another
address or port**.

**"Quota shows this page to another Tailscale sign-in", or "The limit needs your own
address."** An earlier version saved a limit to one Tailscale sign-in. Quota can check it
only when Tailscale Serve on this computer carries the page. If you still use Serve, enter
its address under **Settings → Phone → Use another address or port**. Otherwise **Remove
limit** ends it.

**The code does not work.** A code works once, for ten minutes, and stops after five wrong
tries. Saving a change in **Settings → Phone** ends it too. Choose **Pair a phone** for a
new one.

**The phone asks for a code again after pairing.** Each address needs its own pairing, and
a private window or a browser that clears cookies forgets it.

**"Your computer is not answering."** The computer is off or asleep, Quota is not running,
or the phone is on another network. The page shows the last readings the phone received,
with their age. Leave it open to keep them: opened again while the computer does not
answer, it shows them only at an `https://` address of your own. At every other address
the browser says it cannot open the page.

**"Another program is using port 47823."** The number is the port the page had. Choose
another under **Settings → Phone → Use another address or port**, then scan the new QR
code: the port is part of the address. When it is the port you just entered that is taken,
nothing changes, and paired phones still find the page where it was.

## The app

**I closed Quota and it is still running.** Closing a window hides it to the tray. Use
**Exit** in the tray menu to stop it.

**I cannot find the window.** Click the tray icon. If the mini widget is on, it replaces
the full window; use its expand button, **Open the full window**, or clear **Mini widget**
in the tray menu.

**There is no tray icon on Linux.** Quota uses an AppIndicator tray icon. Some desktops,
such as GNOME, need an extension for it (for example "AppIndicator and KStatusNotifierItem
Support"). Starting Quota again brings its window forward even without the icon.

**Windows or macOS refuses to open Quota after I download it.** The packages are not
signed with an operating-system certificate yet; see [Install](user-guide.md#install).

**An update failed.** Quota keeps running the version you have and offers the update again
after a restart. You can also download the new version from the
[releases page](https://github.com/ShayGus/quota/releases/latest) and install it over the
old one.

## Getting help

The quickest way is **Report a bug**: in the tray menu, behind the bug button in the
header, or in **Settings → Diagnostics**. It offers two choices:

- **Open an issue on GitHub** opens the bug form with your Quota version, operating
  system, view and connected providers already filled in.
- **Copy a prompt for an AI agent** copies a prompt for an AI coding agent, which asks you
  about the problem, shows you the issue for approval and files it for you.

Neither includes account names, keys or file paths. To add more evidence:

1. Turn on **Settings → Privacy → Hide account names** before you take screenshots.
2. Use **Settings → Diagnostics → Export diagnostics** to save a summary of Quota's state.
   It contains no account names, credentials or provider answers, but look through it
   before you share it.
3. Open the log ([where it is](user-guide.md#where-quota-keeps-its-data)) and copy the
   lines around the problem. Check them for anything personal first.
4. If you open an issue by hand instead, use the
   [bug form](https://github.com/ShayGus/quota/issues/new?template=bug_report.yml) and
   include what you did, what you expected, what happened, your Quota version (shown at
   the bottom of Settings), and your operating system.
