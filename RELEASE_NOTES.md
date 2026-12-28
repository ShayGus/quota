# Release notes

What changed in each version, in words for the people using Quota. The newest goes first.

Quota builds this file in, and shows a version's section once, the first time that version
runs after an update. The GitHub release uses the same words. Each section is a
`## version` heading and a list, in plain text. A release can't be built without a section
for its version.

## 0.1.16

- Chrome on Android can now install the phone page as an app from an HTTPS address. In
  0.1.15 it said the app cannot be installed.
- At an HTTPS address, the phone keeps the last page again, so it opens while your
  computer sleeps.

## 0.1.15

- The phone page fits on one screen.
- Chrome can install the phone page as an app from an HTTPS address.

## 0.1.14

- Set up the phone page by choosing a private network address, scanning its QR code in
  Quota, and entering the one-time code. Existing Tailscale setups keep working.
- See token counts separately from account limits. Quota can collect usage from supported
  coding tools and providers, then show recent token use in the app and on a paired phone.
- The compact widget is easier to read. It shows at most two limits on a line and keeps
  each model group's limits together, so account names have more room.
- A limit for one model now says which period it covers, such as H Gemini for its 5-hour
  limit and W Gemini for its weekly one.
- Credits in the compact widget are whole numbers. Click the row for the exact balance.
- The mini widget's background is less see-through, so small letters are easier to read.
- A widget you left at the right side of the screen opens there again when its width
  changes.

## 0.1.13

- Google Antigravity is now available as a provider. Install Antigravity CLI 1.5.22 or
  later, run `agy` and sign in with Google, then choose Google Antigravity in Settings →
  Add account and press **Connect**. Quota reads each model group's 5-hour and weekly
  limits through the CLI.
- Account cards with three rings no longer overlap their reset times, and the rings stay
  level.
- The compact widget stays where you left it when you open a row straight after moving it,
  and saves that chosen spot.
- Settings can turn on a read-only phone page for your account cards. It is off by
  default; pair a phone with a one-time code, then reach the page over a private network.

## 0.1.12

- TypeSafe shows your balance again. TypeSafe changed what it accepts, and Quota took that
  for an ended session, so reconnecting kept saying the sign-in window was closed. If the
  card still asks you to reconnect, do it once.

## 0.1.11

- The mini widget's compact layout is now a small list: one row per account, in columns
  that line up.
- The widget is see-through until you point at it, so it hides less of what's behind it.
- A coloured rim makes the widget easy to spot. It turns amber and flashes when a limit
  runs low.
- Lost the widget? Click the tray icon, choose Find widget, or press Ctrl+Alt+Q. You can
  change the shortcut in Settings.
- The widget snaps to the edges of your screen.
- Click a row for its details, and open the full window from there.
- The widget leaves out limits a provider doesn't report, instead of showing a dash.
- Codex credits read 62,500 instead of 62,500.000000000.
- Report a bug moved from the widget to the tray menu. It's still in the full window and
  in Settings too.
- After an update, Quota now shows you what changed, as it's doing right now.

## 0.1.10

- TypeSafe reads your balance from the same place as its own billing page.
- Ollama Cloud shows your plan's limits again.
