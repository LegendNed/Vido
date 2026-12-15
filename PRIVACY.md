# Privacy policy

_Applies to the Vido app for Windows (installer and portable versions) and the vido.rip website.
Effective 15 December 2026._

> **In short:** Vido records your screen and the audio you choose, and keeps everything on your
> own PC. It has no account, no cloud, no ads, no analytics and no telemetry. Nobody behind Vido
> ever receives your clips, your recordings or anything about how you use the app.
>
> The only thing Vido sends over the internet is an update check to GitHub, and you can turn it
> off.

## Who this is from

Vido is free, open-source software (GPL-3.0) made by its contributors and published at
[github.com/LegendNed/Vido](https://github.com/LegendNed/Vido). Because the source code is public,
anyone can check what this policy says against what the app actually does.

## What Vido records

While its replay buffer is running, Vido continuously captures:

- **Your screen:** the monitor, window or region you pick, including anything shown on it, such as
  chat, notifications or other apps. You can turn the mouse cursor on or off.
- **Desktop audio:** everything your PC plays, which can include voice chat. It's on by default and
  can be turned off in Settings → Audio.
- **Microphones and other inputs:** only the devices you tick. Microphones are off until you turn
  them on, both in first-time setup and in Settings → Audio. Windows also has to allow desktop apps
  to use the microphone.

By default the buffer starts when Vido starts, and Vido starts with Windows. You can change both in
Settings → General, set the buffer to run only while a game is running, or pause it at any time
from the tray or with a hotkey. While it runs, Windows shows that Vido is using your microphone if
one is enabled.

## How long it is kept

- **The replay buffer is rolling.** It only holds the last few seconds you configured (30 seconds by
  default). Anything older is discarded continuously. The buffer is kept in memory, or as temporary
  files in Vido's cache folder if you choose disk storage or the buffer is too large for your
  memory. Those files are deleted as they age out, and any left over are removed the next time Vido
  starts.
- **A clip is only kept when you save it** with the hotkey, the tray or the app, or when you make a
  manual recording. Clips are ordinary video files in your clips folder (`Videos\Vido` by default,
  sorted into a folder per game) and stay there until you delete them. Vido never deletes clips by
  itself, except when you choose "replace the original" in the editor, which moves the old file to
  the Recycle Bin.
- When a clip is saved, Vido copies it to your clipboard by default. You can turn this off in
  Settings → Saving.

## Other things Vido stores on your PC

| What | Where (installed) | Kept until |
| --- | --- | --- |
| Settings | `%APPDATA%\Vido\settings.json` | You reset or delete them |
| Names of games Vido has seen, linked to each game's program path (so clips of one game share a folder) | `%APPDATA%\Vido\games.json` | You delete it |
| Logs: app events and errors, which can include file paths, game and device names | `%LOCALAPPDATA%\Vido\logs` | Rotated: at most 5 files of 5 MB, oldest removed first |
| Cache: buffer files, clip thumbnails, editor previews, clips waiting to be re-encoded, downloaded updates | `%LOCALAPPDATA%\Vido\cache` (can be moved in Settings → Advanced) | Buffer files, staged clips and updates are removed once used; editor previews after a day; thumbnails until you delete the cache |
| The app window's web storage (Microsoft WebView2) | `%LOCALAPPDATA%\com.vido.desktop` | You delete it |

The portable version keeps all of these in the `data` folder next to `vido.exe` instead. Its clips
still go to `Videos\Vido` unless you change the clips folder.

To work out which game you're playing, Vido looks at the program in the foreground and checks it
against games installed by Steam, Epic, GOG, EA app, Ubisoft Connect and the Windows Game Bar list,
all read locally. It doesn't look anything up online.

## What is sent over the internet

- **Update check.** While "Check for updates automatically" is on (Settings → General), Vido
  downloads a small file describing the latest release from GitHub shortly after it starts and then
  every 6 hours. If you choose to update, it downloads the new version from GitHub. These requests
  contain nothing about you or your clips, but like any web request GitHub sees your IP address and
  the request itself. GitHub's handling of that is covered by the
  [GitHub General Privacy Statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement).
- **Installer only:** if the Microsoft Edge WebView2 Runtime is missing, the installer downloads it
  from Microsoft.

Vido never uploads clips, recordings, screenshots, audio, logs, settings or usage data. If you
share a clip, for example by pasting it into a chat app, that app's own privacy policy applies to
it.

**"Run command" after saving** is an optional action you set up yourself. Vido runs the command you
entered and nothing else. Whatever that command does with your clip is up to you.

## Deleting your data

- **Clips:** delete them in Vido (Clips or Storage page) or in File Explorer.
- **Settings:** Settings → General → "Reset settings and run setup" restores the defaults.
- **Everything else:** quit Vido from the tray, then delete the folders listed above. For the
  portable version, delete its folder.
- **Uninstalling** removes the app but leaves your clips and the folders above in place, so a
  reinstall keeps your setup. Delete them yourself if you want them gone.

## The website

vido.rip is a static site hosted by Cloudflare. It uses no cookies, analytics or trackers, and loads
its fonts, images and video from vido.rip itself. Cloudflare processes the technical data needed to
deliver and protect the site, such as your IP address, under the
[Cloudflare Privacy Policy](https://www.cloudflare.com/privacypolicy/). Download links go to GitHub.

## Children

Vido collects no personal information from anyone, including children.

## Changes and contact

If this policy changes, the new version is published at
[vido.rip/privacy](https://vido.rip/privacy) with a new effective date, and its history is visible in
the [project's repository](https://github.com/LegendNed/Vido/commits/main/PRIVACY.md). Questions or
concerns: [open an issue on GitHub](https://github.com/LegendNed/Vido/issues/new).
