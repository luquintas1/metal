[Português](README.md) · **English**

# Metal

A new desktop for Windows, in a single program: a bar at the top, a dock, search, notifications and windows that arrange themselves.
Made in Rust with [Rune](https://github.com/anomalyco/rune), the framework of OpenCode.

![The bar, the settings, the bunny's little house and the quick panel](docs/metal.png)

The whole interface is in English and in Portuguese. Metal starts in the language of Windows, and you can choose another one in `/config`, **General**, **Idioma / Language**. It changes at once. The pictures here are of the Portuguese one.

## Install

Download `metal-...-setup.exe` from the [latest release](https://github.com/luquintas1/metal/releases/latest) and open it. It needs Windows 10 (2004) or 11, 64-bit.
It doesn't ask for an administrator: it installs only for you.

**The installer is not signed yet.** Windows shows "Windows protected your PC": click **More info** and then **Run anyway**.
To check the file first, compare it with the `SHA256SUMS.txt` on the same page:

```powershell
Get-FileHash metal-0.2.0-setup.exe
```

While it is open, metal hides the taskbar, arranges the windows, uses shortcuts with `Alt` and shows the notifications in place of Windows.
Everything goes back when it closes: `Alt-Space` and `/quit`. The search, the arranging of windows and the notifications can be adjusted in `/config`.

### Updating

Metal updates by itself, without asking: when it opens, it looks for a new version, downloads the installer of the release, checks the SHA-256 that GitHub tells, installs it and
opens the new one. If one comes out while metal is open, it is only downloaded, and installed the next time it opens. The bar shows `↑` and its number: a click updates right away.
What changed in each one is in `/config`, **General**. To stay on the version you have: turn off **Update by itself**, in the same place. 0.1.1 and earlier don't have this yet: install the new one over them.

To remove it: Windows Settings, Apps, Metal. Your settings stay in `%LOCALAPPDATA%\Metal`; delete the folder if you don't want to keep them.

### Complete Neovim

The installer has the option **Also install a complete Neovim**, which starts unchecked. It downloads some 250 MB, takes some 900 MB, and brings:

- [Neovim](https://neovim.io) and [Neovide](https://neovide.dev), in the colors of metal, which change along with `/config`. Its menus are in Portuguese
- Completion and errors in TypeScript, React, Tailwind, ESLint, PHP, CSS, HTML and JSON, and in Rust if you have rust-analyzer
- Terminal, a panel for Claude or Codex, git, database queries, debugger, mermaid diagrams and image previews

Open it with `/nvim` or from **Metal's Neovim**, in the Start menu. `Space ?` shows all the shortcuts.
A Neovim that you already have doesn't change: the config of this one is in `%LOCALAPPDATA%\metal-nvim`. What you change in it stays, also when metal is removed.
When metal updates by itself, Neovim stays as it is. To update it too, or if the internet failed halfway, run the installer of the latest version: it only downloads what is missing.

### What doesn't come with it


- `/yt` plays in [mpv](https://mpv.io) with [yt-dlp](https://github.com/yt-dlp/yt-dlp), if they are in the `PATH` or in `%USERPROFILE%\tools`. Without them, the video opens in the browser
- `/stremio` also plays in mpv. Torrent videos need [Stremio](https://www.stremio.com) installed: metal uses its server, without opening the window
- `/nvim` uses the Neovim of the installer, or the [Neovide](https://neovide.dev) that is in the `PATH` or in `%USERPROFILE%\tools`. Without any, the command doesn't show up
- `/sp`, for Spotify, uses a separate player that isn't published yet. Without it, the Spotify commands and tab don't appear

## What there is

| Where | What it does |
| --- | --- |
| `Alt-Space` or the logo | Opens the spotlight: apps, windows, Windows settings, files, math and `/commands` |
| `task manager` in the spotlight | Opens the tools, the Settings pages and the Control Panel of Windows. The name works in English or in Portuguese, whatever the language of Windows, and so does what you want to change: `resolution`, `dark mode`, `uninstall`, `regedit` |
| `10 in to cm` in the spotlight | Converts measures, currencies and times, and `Enter` copies the result. See [Conversions](#conversions) |
| `Alt-Space` and then `Alt-4` | The history of what you copied: text, images and files. `Enter` pastes into the window you were in. See [Clipboard](#clipboard) |
| `/yt lofi` in the spotlight | Lists YouTube videos with thumbnails. `Enter` plays in mpv |
| `/sp tim maia` in the spotlight | Lists Spotify songs. `Enter` plays without opening Spotify, and the island shows the song. Similar ones come after it |
| `/stremio matrix` in the spotlight | Finds movies and series. `Enter` goes into the season, the episode and the videos of your addons, and plays in mpv with subtitles in English (in Portuguese, if metal is in Portuguese). `Esc` goes back. With nothing after it, shows what you were watching and what is popular. See [Stremio](#stremio) |
| `/nvim metal` in the spotlight | Opens a project in Neovim, through [Neovide](https://neovide.dev). Projects are the folders with a `.git`, the ones you touched last first. It also finds other folders by name |
| `/twitter` in the spotlight | Opens X in a window of its own, without tabs, in the default browser. If it is already open, goes to it |
| `/timer 10` in the spotlight | Counts down on the island. Takes `1h30`, `90s`. With `0`, stops |
| `/processes` in the spotlight | Lists the open programs, with the processor and memory of each one. What comes after it filters: `/processes chrome`. `Enter` twice closes one. See [Processes](#processes) |
| `/config` in the spotlight | **Colors**: the accent color, the theme and a color of its own for the bar, the dock and the island, ready-made or with a hue and shade slider. **Text**: any installed font, and the size. **Windows**: whether metal arranges the windows, corners, the space between them and the opacity of the ones without focus. **General**: the language, what metal shows, whether it measures the internet, whether it keeps what is copied, and the version. **Dock**: position (bottom or right), icon size, zoom, hiding by itself and the recycle bin. **Keys**: the shortcuts of the windows. Everything changes at once |
| `Alt-Shift-s` | Screenshot. The screen freezes on every monitor: drag for an area, click for the window under the mouse, or press `Enter` (or space) for the whole monitor. When you let go it is already copied. A magnifier shows the size and the exact edge. `Esc` or the right button cancels. A click on the notice that appears saves it in the Screenshots folder, in your Pictures, and opens it. It also works without arranging the windows. To change the keys: `/config`, **Keys** |
| `/windows` in the spotlight | Turns the automatic arranging of windows on or off. See [Windows](#windows) |
| `/spotify` in the spotlight | Opens the **Spotify** tab of `/config`: Soloist, the API key (with the link to get one) and your account. The key goes straight to Soloist, which keeps it in `%LOCALAPPDATA%\metal`: metal doesn't keep it |
| `metal.` | The logo, in letters of light with a 3D trail, and the dot is a gyroscope like the one of the clock. It sways with the mouse over it, and a click opens the spotlight |
| The gyroscope, beside the time | In 3D: the outer ring lights up with the minutes, the inner one with the hours |
| Island, on the clock | Grows with the music (cover, time and name), the volume, the timer and what has just changed. With the mouse over it, or a click, it opens the player, the calendar and the timer. Can be turned off in `/config` |
| Song lyrics | The balloon beside the name of the song, on the open island, shows the lyrics under the player. The current line stays in the middle and moves with the song. The mouse wheel reads ahead, and a little later it comes back. A click on a line takes the song to it, if the player allows. When the time of each line isn't known, it shows the lyrics standing still, and says so. Can be turned off in `/config`, **General**, **Song lyrics** |
| Notifications | The ones of every program appear under the bar, on the right, in place of the Windows ones. Click: goes to the program. `×`: dismisses it. With the mouse over them, they wait. Their buttons and the old ones are in `Win-A`. Can be turned off in `/config` |
| Numbers | Workspaces |
| Rings | Processor, memory and battery (if there is one). The ring fills up with the number. It changes color with the processor or the memory above 80%, or with the battery running out. The bolt: charging. A click on the processor or on the memory one opens the [processes](#processes), from the one that uses the most to the one that uses the least |
| Network and volume pill | Icon, bar and numbers of each one. The network ones are the response time and what is being downloaded (`↓`) and uploaded (`↑`) per second |
| Globe `23ms` | The quality of the internet. The number is the response time, and the bar combines it with how much it varies and what is lost on the way. It measures every 5 seconds, with a `ping` to 1.1.1.1. If nothing comes back, it becomes `down`. Where the network doesn't allow measuring, or with the measurement turned off in `/config`, it shows `ok`. Without internet, it becomes `NO INTERNET`, `DISCONNECTED` or `SIGN IN TO NETWORK` (when the network asks for a sign-in in the browser). Click, or `/network` in the spotlight: opens the [quick panel](#quick-panel) |
| Volume | Click: mixer, with the volume of each program. Mouse wheel: volume. Right button: mute |
| Microphone and camera | Only appear while a program uses one of them, with its name. Click the microphone: mutes it, and the icon is crossed out; another click turns it on again. Click the camera or the name: opens the panel with [what is using them](#microphone-and-camera). Can be turned off in `/config`, **General** |
| `⏻` | Lock, sleep, sign out, restart or shut down. What closes programs asks again |
| The bunny of liquid metal | Walks along the bar and sleeps, also when the computer is very busy. It comes to the mouse, and jumps for joy with a click. It needs care: a balloon shows of what kind. Right button, or `/bunny` in the spotlight: opens its [little house](#bunny) |
| `▴` | Shows the Windows taskbar, with the icons beside the clock |
| Dock | Click: opens, goes back to the last window used, goes to the next one or minimizes. Middle button: opens another one. Right button: lists the windows, opens another one, keeps it in the dock or closes |

The dock covers the whole side, in the color of the bar and joined to it by a round corner, with liquid metal on the edge and around the icon in focus. The icons grow
under the mouse and show the name, each dot is an open window, and the icon jumps while the program opens. When it hides by itself, it comes back
with the mouse at the edge of the screen. At the bottom, it makes room for the Windows taskbar when `▴` shows it.

In the dock, the programs pinned to the Windows taskbar come first, then the open ones. What you keep or remove with the right button is only for
metal and stays in `metal-dock.json`. In the menu, `↑↓` chooses, `Enter` opens and `Delete` closes the window.
The settings of `/config` stay in `metal.json`, and the color, the corners, the space and the opacity in `appearance.json`. With the keyboard: `↑↓` chooses, `←→` changes.
The themes are OpenCode, Frosted, Black, Tokyo Night, Catppuccin, Rosé Pine, Gruvbox, Nord, Pink, Cherry, Cotton candy and Light. They are only for metal, and each one uses the chosen color.
Over a light color, the text and the accent color get darker by themselves until they can be read.
In Frosted, the spotlight and the panels are of frosted glass: they blur a picture of the screen taken when they open, so what moves behind them stays still.
In the bar and the dock, which have nothing behind them, the glass only has a light in the chosen color.
The animations stop when Windows is set not to show animations. Their times are in `src/look.rs`.

The window in focus gets a border of liquid metal, and all of them get round corners. On Windows 10 this is drawn over
them, in small windows that let clicks through.

To quit, `/quit` in the spotlight. The Windows taskbar comes back by itself, also if the program crashes. If one day it doesn't:

```powershell
& "$env:LOCALAPPDATA\Programs\Metal\metal.exe" --restore
```

The commands work with the names of both languages, whatever the one of the interface: `/processes` and `/processos`, `/quit` and `/sair`. The list shows the ones of yours.

## Games and full screen

With a game, a video or a slide in full screen, the bar, the dock, the island and the notifications leave that monitor, and come back when it closes or is no longer
in front. On the other monitor everything goes on, and using it doesn't bring anything over the game.

While a game is in front, metal's shortcuts are the game's too, including `Alt-Space`. To get out, `Alt-Tab`. In a browser or player
in full screen, the shortcuts still work.

## Quick panel

- **Internet**: whether it works, through what (cable, Wi-Fi or another), the speed right now, the quality (the response time and what was lost in the last minute), the address of this PC and the router
- **Wi-Fi**: turns it on and off, and lists the first three networks. A click on a saved one joins it. A new one opens the Windows settings, which ask for the password
- **Bluetooth**: turns it on and off, and shows what is connected. To pair, a click on the name opens the Windows settings
- The volume, and the switches: windows, notifications, hiding the dock and the Windows taskbar

Wi-Fi and Bluetooth only appear if you have them. Whether there is internet is what Windows says.

## Microphone and camera

Windows writes down when each program starts and stops using the two, and metal reads it. In the panel, a click on a program goes to its window.

- **Muting** is for every microphone connected to the computer, because a program can use any of them. A headset that arrives later is muted too.
  When you turn it on again, only what metal muted comes back: what was already muted stays so
- If you turn a microphone on somewhere else, metal follows and doesn't mute it again. It only shows muted when all of them are
- The mute is Windows' own, and stays if metal closes. While it is metal's, the sign stays in the bar even when turned off in `/config`. Removing metal turns the microphone back on. Music programs that talk straight to the sound card (ASIO, exclusive mode) may not obey it
- **The camera has no off button.** Windows doesn't have one: the permission is only looked at when the program opens the camera, and programs from outside the store can go around it. To turn it off, use the program. The panel takes you to it and to the Windows permissions
- To have a shortcut: in `/config`, **Keys**, click the `+` of **Mute the microphone**. It comes without keys, and whoever already had a `keys.txt` needs to add a line to it, such as `alt+n = mic`. Like the others, it only works while metal arranges the windows. With nothing using the microphone, the bar shows for 3 seconds how it ended up

## Processes

What each open program uses, in a panel that opens with a click on the processor ring or on the memory one. `/processes` in the spotlight shows the same list and filters it.

- One line for each program: the many processes of a browser count together. The ones without a window are dimmer
- **Processor**: the part of the whole computer it used in the last second, as in the Task Manager. The total at the top is the one of the ring
- **Memory**: what is only its own (the private working set), the same number as in the Task Manager. The sum isn't the total of the ring, which includes what programs share and what belongs to Windows itself
- **Close** (`×` or `Delete`) asks its windows to close, and it can still ask whether to save. With many windows, it asks again. If it stays open, or if it has no window, you can force it: it asks again, and what wasn't saved is lost
- Metal, the services and what Windows needs to work can't be ended. Programs opened as administrator are protected by Windows, and the line says so
- While the mouse is on the list, or a program is chosen, nothing changes places. The ones that close stay dimmed until you let go

With the keyboard: `↑↓` chooses, `Enter` goes to its window, `Delete` closes, `←→` changes the order. It only measures while the list is open, once a second.

## Conversions

In the spotlight, with `in`, `to`, `em` or `para`, in English or in Portuguese, with or without accents. The answer is the first line.

- **Measures**: `180 lb to kg`, `72 f to c`, `100 km/h to mph`, `1h30 to min`, `1/2 in to mm`. Length, weight, volume, area, speed, time, temperature, energy, power, pressure and data. Without internet
- **Data**: KB, MB and GB go in steps of 1000. To count in steps of 1024, as Windows does, use KiB, MiB and GiB. The line says which one was used. Gallon, cup and fluid ounce are the US ones
- **Currencies**: `50 usd to brl`, `R$ 100 to dollars`, `€20 to reais`. The line shows the day of the rate. It is a reference of the central banks, not the price of a bank or card. Without internet, the last saved one is used
- **Times**: `15h in tokyo`, `9:30 ny to lisbon`, `now in london`. Daylight saving time is that of today, by the data of Windows, and the line tells when it is already another day there
- Without saying to what, `50 usd` goes to the currency of the Windows region, `180 lb` to kg and `9:30 ny` to the time here
- `1.500` is one thousand five hundred or one and a half, depending on the number format of Windows. When in doubt, the line shows what was understood. The answers are always written with a decimal comma

## Clipboard

`Alt-Space` and `Alt-4` show what was copied since metal opened, from the newest to the oldest, with the program it came from and how long ago.
With the spotlight closed, `Alt-4` still goes to workspace 4.

- Type to filter, no accents needed. The name of the program works too
- `Enter` or a click: pastes into the window you were in. If it doesn't allow it, like the ones of an administrator, it only copies, and the footer says `copy` instead of `paste`
- `Ctrl-P`: pins or unpins. `Delete`: removes from the history. `Ctrl-Shift-Delete` twice, or **clear all**: removes everything but the pinned ones
- `Esc`, or `Alt-4` again: back to the search

All of it stays in memory only, never on the disk, and is gone when metal closes, the pinned ones too. What password managers mark as secret is left out.
It holds 100 items and 64 MB, with up to 30 pinned; the oldest leave first. Texts over 4 MB and images that are too large (80 MB uncompressed) are left out.
From a text only the text comes back, without the formatting. To turn it off, and forget everything: `/config`, **General**, **History of what is copied**.

## Stremio

The videos come from the addons, as in Stremio. Metal starts with the ones that only say where to watch (WatchHub) and bring subtitles (OpenSubtitles).

- `/stremio addons` lists the installed ones and the ones Stremio makes known. `Enter` installs, and on an installed one removes it. `/stremio addons subtitles` filters
- For one that isn't on the list, paste its link: `/stremio https://.../manifest.json`. `stremio://` links work too
- The ones that say `set up` open their page in the browser. At the end, copy the link it gives and paste it here
- The movie goes on from where it stopped, in the same video. If one doesn't open, the list comes back for you to choose another

The addons are separate: the ones of your Stremio account don't come here. They stay in `%LOCALAPPDATA%\Metal\stremio.json`, with the keys you may
have put in them. Each addon is made by someone, and what it offers is up to them.

## Bunny

A little pet to take care of. While its house is open, it leaves the bar and stays there.

- **Tummy, joy, energy and cleanliness** go down with time. Hay never runs out. Carrots feed more and make it happy, but they are won in the game
- After eating it leaves little balls on the floor, in the house and on the bar. A click cleans up
- With full hunger or dirt for 3 hours, it gets sick until it takes the medicine. It doesn't die
- With care, it grows: baby, young (40) and adult (150). A click on the name changes it
- **Play**: jump over the metal with space, `↑` or a click, and grab the carrots. It takes a bit of energy and food
- After 10 minutes with nobody at the computer, or with metal closed, everything goes down very slowly and stops at 20%, and it rests

With the keyboard: the arrows choose, `Enter` does it. Turned off in `/config`, time doesn't pass for it. How it is doing stays in
`%LOCALAPPDATA%\Metal\pet.json`.

## Windows

Metal arranges the windows by itself. To turn it off: `/config`, **Windows**, **Arrange the windows**. `/windows` in the spotlight does the same, and `Alt-Shift-e`
only turns it off. Without it there are no workspaces and no window shortcuts, and each one stays where you put it; the bar, the dock and the rest go on.
The choice stays in `metal.json` (`"tiles": false`).

The shortcuts are in `keys.txt`, which starts [like this](src/keys.en.txt), and there are two ways to change them, which edit the same file:

- In `/config`, tab **Keys**: click the keys and press the new ones, or the `+` to add another. If they already belong to another action, it asks
- In an editor: saving is enough. This is where new actions come in, such as opening another program. The comments stay as they are

If another program already uses one of them (the NVIDIA panel wants `Alt-R`),
metal comes first while it is open.

- Each workspace has a layout, and the place of each window depends only on it, not on which one was in use. A new window gets the last place

  | Shortcut | Layout |
  | --- | --- |
  | `Win-Alt-1` | **Fibonacci**, the default: the first takes the left half, and each of the others, half of what is left |
  | `Win-Alt-2` | **Main**: the first takes the left half, and the others are stacked on the right |
  | `Win-Alt-3` | Equal **columns** |
  | `Win-Alt-4` | Equal **rows** |
  | `Win-Alt-5` | **Grid** |

- The shortcut of the layout already in use puts the sizes back to normal. To change who is in each place: `Alt-Shift` and the arrows, or the mouse
- `Alt-g` takes the window in use to the largest space
- `Alt-Shift-s` is now the [screenshot](#what-there-is), and taking the workspace to the monitor below moved to `Alt-Shift-x`. Whoever already had a `keys.txt` gets this in it, only once, and only if that line hadn't been changed. If `Alt-Shift-s` was already something else, it still is, and the screenshot has no keys in `/config`
- Whoever already had a `keys.txt` needs to copy the `layout` and `promote` lines of the [new one](src/keys.en.txt) to it
- Maximized, in full screen, minimized or floating, a window keeps its place and goes back to it
- With the mouse: drop it over another, and the two change places. On another monitor, it moves there. By the edge, it changes size
- Windows of a fixed size, like the League of Legends client, float in their own size, and no shortcut changes that. The ones that start in full screen stay so
- Only the ones side by side become transparent without focus. With another window behind, the text would mix

The windows of the other workspaces are hidden. If metal crashes, they appear by themselves. If not, `metal.exe --restore`.
Windows of programs opened as administrator are not moved: Windows doesn't allow it.

## Privacy

Metal doesn't collect data and has no telemetry. What leaves the computer:

- A `ping` to 1.1.1.1 (Cloudflare) every 5 seconds, when there is internet, to measure the quality. To turn it off: `/config`, **General**, **Measure the internet (ping)**
- A question to the GitHub API when it opens and every 3 hours, when there is internet: which is the latest version. It only carries the version of your metal, in the `User-Agent`. If there is a new one, it is downloaded from there. To turn it off: `/config`, **General**, **Update by itself**
- With the lyrics open on the island, the title, the artist, the album and the length of the song go to [LRCLIB](https://lrclib.net), which keeps the lyrics. Just listening sends nothing. The lyrics stay in memory, and are gone when metal closes. To turn it off: `/config`, **General**, **Song lyrics**
- What you search for with `/yt` goes to YouTube, with the language of metal (English and the United States, or Portuguese and Brazil), and with `/sp` to Spotify. Only when you use them
- When you type a currency conversion, a request for the table of rates to [frankfurter.dev](https://frankfurter.dev), at most every 6 hours. It is always the same request, for the whole table: neither the amount nor the currencies leave here. The last one stays in `%LOCALAPPDATA%\Metal\rates.json`
- What you search for and open with `/stremio` goes to Stremio and to the addons you installed. In a torrent, the others downloading it see your internet address, and you send them parts of the video while you watch
- If you choose Neovim in the installer, its programs come from GitHub, nodejs.org, npm and hpjansson.org, and each one is checked. After that, the TypeScript completion may look in npm for the types of the packages that a project uses

The titles of the windows, the notifications and the files the search finds stay in memory and go nowhere. So does what uses the microphone and the camera: metal
opens neither of them, and only keeps, in `%LOCALAPPDATA%\Metal\mic.json`, which microphones it muted.
Screenshots only go to the clipboard, and to a file if you click to save. The Windows history (`Win-V`), if it is on, keeps what is copied and may sync it.

## Code signing policy

Signing will be requested from the free program for open source, and doesn't apply to the published versions yet. When it does:

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- Committers, reviewers and approvers: [luquintas1](https://github.com/luquintas1)
- Privacy: the section [above](#privacy)

Only what [GitHub Actions](.github/workflows/build.yml) built from this repository is signed.

## Building

```powershell
cargo build --release
```

It needs Rust and the Visual Studio Build Tools, with the Windows SDK. The first time takes about 15 minutes, because of Rune.
The installer comes from [Inno Setup](https://jrsoftware.org/isinfo.php) 6.5 or newer, with the steps of the [workflow](.github/workflows/build.yml). The icon, from `assets/icon.py`.

If you keep your settings with your dotfiles, you can put a `metal.json` in `~/dotfiles`, or in the folder of the `DOTFILES` variable: metal uses that folder
instead of `%LOCALAPPDATA%\Metal`. If there is an `appearance.ps1` in it, it gets `-Accent`, `-Radius`, `-Gap` and `-Dim` with each change, to take the look to other programs.

## Contributing

How a pull request becomes a version, and how to publish: [CONTRIBUTING.md](CONTRIBUTING.md) (in Portuguese).

## Code

- `src/lang.rs`: the two languages. Each text has both side by side, where it is used: `tr("agora", "now")`
- `src/tree.rs`: where each window goes, knowing nothing about Windows. `src/tiler.rs`: takes that to the real windows
- `src/keys.rs`: the shortcuts, `keys.txt` and waiting for a key. `src/shortcuts.rs`: their tab in `/config`
- `src/worker.rs`: watches the computer and publishes a picture of it (`src/hub.rs`) that the windows read
- `src/sys.rs`, `src/taskbar.rs`, `src/wm.rs`: Windows, the taskbar and the reserved space, and turning the arranging on and off
- `src/quality.rs`: measures the quality of the internet
- `src/bar.rs`, `src/dock.rs`, `src/spot.rs`: what you see. `src/gauge.rs`, `src/gauge.wgsl`, `src/meter.wgsl`, `src/dial.wgsl`: the rings, the little bars and the gyroscope of the bar. `src/logo.rs`, `src/logo.wgsl`: the logo. `src/studio.wgsl`: what it and the gyroscope share. `src/look.rs`: colors and text
- `src/place.rs`: where the bar and the dock go, and what is left for the windows. `src/tile.rs`: the icons of the dock, all in the same shape
- `src/island.rs`: the island, in a window over the bar. `src/live.rs`: what it tells, with the volume. `src/media.rs`: what is playing, in any program that talks to Windows. `src/timer.rs`: the timer
- `src/lyrics.rs`: the lyrics of the song, from LRCLIB: what to ask, which answer fits and the time of each line. `src/verses.rs`: how they look on the island
- `src/toasts.rs`: the notifications, and how Windows stays quiet: Focus Assist goes to "Alarms only" while metal is open. Whoever already uses Focus Assist still sees none
- `src/shot.rs`: the screenshot, from the shortcut to the file. `src/still.rs`: the frozen screen, with the choice and the magnifier. They are plain Windows windows, without Rune, to open at once
- `src/menu.rs`: the menu of the right button in the dock. `src/pins.rs`: what was kept or removed with it
- `src/yt.rs`: the YouTube search, the thumbnails and mpv
- `src/sp.rs`: the Spotify search. What plays is another program, `sp.exe`
- `src/system.rs`: the list of the Windows settings and tools the spotlight knows
- `src/stremio.rs`: the movies, the addons and the Stremio server
- `src/net.rs`: the internet, Wi-Fi and Bluetooth. `src/radios.rs`: what turns the two on and off. `src/quick.rs`: the quick panel
- `src/privacy.rs`: what uses the microphone and the camera, the notice in the bar, the panel and the mute
- `src/procs.rs`: measures the open programs, with a single question to Windows, and closes or ends one. `src/tasks.rs`: their list, in the panel and in the spotlight
- `src/mixer.rs`, `src/panel.rs`: the volume of the programs, and the panel of the mixer, the power and the settings
- `src/colors.rs`: the math of colors, and text that can be read over any of them. `src/fonts.rs`: the installed fonts
- `src/themes.rs`: the themes, and the color of the bar. `src/frost.rs`: the glass of Frosted
- `src/update.rs`: asks GitHub whether there is a new version, downloads it, checks it and calls the installer when it opens
- `src/settings.rs`: the settings of `/config`, and how they are saved
- `src/bunny.rs`, `src/bunny.wgsl`: what the bunny does, and its 3D model. It only lives on the main monitor, if it is 1800 points wide or more
- `src/pet.rs`: what the bunny needs, and what time and care change. `src/care.rs`: its little house. `src/hop.rs`: the game
- `src/corners.rs`, `src/frames.rs`: the round corners and the border of the window in focus
- `src/metal.rs`: the liquid metal. It only moves for a few seconds, when something happens or the mouse goes over it
- `src/clip.rs`: the history of what is copied. `cargo test copies_for_real -- --ignored` tests it with a clipboard of its own, without touching yours
- `src/search.rs`, `src/open.rs`, `src/calc.rs`: what the search finds, and the calculator
- `src/convert.rs`: the conversions of the spotlight. `src/rates.rs`: the currencies and the rates. `src/zones.rs`: the cities and the time in each one

To see it without opening windows, with made-up data. `METAL_LANGUAGE` chooses the language, `en` or `pt`, and without it the settings do:

    $env:METAL_LANGUAGE = "en"
    cargo run -- --window bar-0 --size 1920x32 --snap barra.png
    cargo run -- --window bar-0 --scene notebook --size 1920x32 --snap barra-notebook.png
    cargo run -- --window spot --scene conversao --snap conversao.png
    cargo run -- --window spot --scene conversao-dados --snap conversao-dados.png
    cargo run -- --window spot --scene youtube --snap youtube.png
    cargo run -- --window spot --scene stremio --snap stremio.png
    cargo run -- --window spot --scene copiar --snap copiar.png
    cargo run -- --window panel --scene mixer --snap mixer.png
    cargo run -- --window panel --scene config --snap config.png
    cargo run -- --window panel --scene janelas --snap config-janelas.png
    cargo run -- --window panel --scene dock --snap config-dock.png
    cargo run -- --window panel --scene atualizar --snap config-atualizar.png
    cargo run -- --window bar-0 --scene atualizar --size 1920x32 --snap barra-atualizar.png
    cargo run -- --window panel --scene fonte --snap config-fonte.png
    cargo run -- --window panel --scene atalhos --snap config-atalhos.png
    cargo run -- --window panel --scene rapido --snap rapido.png
    cargo run -- --window panel --scene rapido-sem --snap rapido-wifi.png
    cargo run -- --window panel --scene rapido-notebook --snap rapido-notebook.png
    cargo run -- --window panel --scene processos --snap processos.png
    cargo run -- --window panel --scene processos-memoria --snap processos-memoria.png
    cargo run -- --window spot --scene processos --snap processos-busca.png
    cargo run -- --window panel --scene coelho --snap casinha.png
    cargo run -- --window panel --scene coelho-jogo --snap jogo.png
    cargo run -- --window bar-0 --scene coelho --size 1920x32 --snap barra-coelho.png
    cargo run -- --window bar-0 --scene privacidade --size 1920x32 --snap barra-privacidade.png
    cargo run -- --window bar-0 --scene privacidade-mudo --size 1920x32 --snap barra-mudo.png
    cargo run -- --window panel --scene privacidade --snap privacidade.png
    cargo run -- --window menu --scene janelas --snap menu.png
    cargo run -- --window island-0 --scene aberta --snap ilha.png
    cargo run -- --window island-0 --scene letra --snap letra.png
    cargo run -- --window island-0 --scene letra-sem-tempo --snap letra-parada.png
    cargo run -- --window island-0 --scene letra-nenhuma --snap sem-letra.png
    cargo run -- --window toasts --scene cheia --snap notificacoes.png
    cargo run -- --window toasts --scene foto --snap foto-aviso.png
    cargo run -- --shot foto.png arrastar
    cargo run -- --shot foto-clara.png janela Claro
    cargo run -- --shot foto-dois-monitores.png dois
    cargo run -- --window bunny --snap coelho.png

To measure the screenshot on this computer, without showing, keeping or copying anything:

    cargo test how_long -- --ignored --nocapture

To test the windows with some of its own, without closing the metal in use. It waits for 45 seconds with nobody at the computer, and stops if someone comes back:

    cargo run -- --tiles result.txt

To see whether everything gets out of the way of a game, with a window that looks like one:

    cargo run -- --game result.txt

To see only the dock for some seconds, with your programs, without closing the metal in use (side, size, zoom):

    cargo run -- --dock bottom 48 60

## License

[MIT](LICENSE). The licenses of what goes inside the program are in `THIRD-PARTY.txt`, in the folder where it is installed.
