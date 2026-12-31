[Português](README.md) · **English**

# Metal

A new desktop for Windows, in a single program: a bar at the top, a dock, search, notifications and windows that arrange themselves.
Made in Rust with [Rune](https://github.com/anomalyco/rune), the framework of OpenCode.

![The bar and the settings](docs/metal.png)

The whole interface is in English and in Portuguese. Metal starts in the language of Windows, and you can choose another one in `/config`, **General**, **Idioma / Language**. It changes at once. The pictures here are of the Portuguese one.

## Install

Download `metal-...-setup.exe` from the [latest release](https://github.com/luquintas1/metal/releases/latest) and open it. It needs Windows 10 (2004) or 11, 64-bit.
It doesn't ask for an administrator: it installs only for you.

**The installer is not signed yet.** Windows shows "Windows protected your PC": click **More info** and then **Run anyway**.
To check the file first, compare it with the `SHA256SUMS.txt` on the same page:

```powershell
Get-FileHash metal-0.3.0-setup.exe
```

While it is open, metal hides the taskbar, arranges the windows, uses shortcuts with `Alt` and shows the notifications in place of Windows.
Everything goes back when it closes: `Alt-Space` and `/quit`. The search, the arranging of windows and the notifications can be adjusted in `/config`.

### Updating

Metal updates by itself, without asking: when it opens, it looks for a new version, downloads the installer of the release, checks the SHA-256 that GitHub tells, installs it and
opens the new one. If one comes out while metal is open, it is only downloaded, and installed the next time it opens. The bar shows `↑` and its number: a click updates right away.
What changed in each one is in `/config`, **Update**. To stay on the version you have: turn off **Update by itself**, in the same place. 0.1.1 and earlier don't have this yet: install the new one over them.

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
| `/config` in the spotlight | **Colors**: the accent color, the theme and a color of its own for the bar, the dock and the island, ready-made or with a hue and shade slider. **Text**: any installed font, and the size. **Motion**: the metal that flows, the pointer and how windows move. **Windows**: whether metal arranges the windows, corners, the space between them and the opacity of the ones without focus. **Bar and island**: what is shown at the top of the screen. **Mixer**: its style. **General**: the language and whether it keeps what is copied. **Update**: the version. **Dock**: position (bottom or right), icon size, zoom, hiding by itself and the recycle bin. **Shortcuts**: the keys of the windows. The sections are at the left, and any letter starts a search in them. Everything changes at once |
| `Alt-Shift-s` | Screenshot. The screen freezes on every monitor: drag for an area, click for the window under the mouse, or press `Enter` (or space) for the whole monitor. When you let go it is already copied. A magnifier shows the size and the exact edge. `T` switches to copying the text of the area instead of the picture, and `T` again goes back. Windows reads it, on this computer, in the languages installed in it: small letters may come out wrong, like `1` for `l`. `Esc` or the right button cancels. A click on the notice that appears saves it in the Screenshots folder, in your Pictures, and opens it. It also works without arranging the windows. To change the keys: `/config`, **Shortcuts** |
| `Alt-Shift-g` | Records the screen. Choose as in the screenshot: drag, click a window, or press `Enter` for the monitor. The bar shows the red dot and the time once it is really recording. The same keys, or a click there, stop it. The MP4 goes to the Screen Recordings folder, in your Videos, and is already copied to be pasted in a conversation. It has the sound of the computer. `Alt-Shift-m` records with the microphone too |
| `/windows` in the spotlight | Turns the automatic arranging of windows on or off. See [Windows](#windows) |
| `/spotify` in the spotlight | Opens the **Spotify** tab of `/config`: Soloist, the API key (with the link to get one) and your account. The key goes straight to Soloist, which keeps it in `%LOCALAPPDATA%\metal`: metal doesn't keep it |
| `metal.` | The logo, in letters of light with a 3D trail, and the dot is a gyroscope like the one of the clock. It sways with the mouse over it, and a click opens the spotlight |
| The gyroscope, beside the time | In 3D: the outer ring lights up with the minutes, the inner one with the hours |
| Island, on the clock | Grows with the music (cover, time and name), the volume, the timer and what has just changed. With the mouse over it, or a click, it opens the player, the calendar and the timer. Can be turned off in `/config` |
| Song lyrics | The balloon beside the name of the song, on the open island, shows the lyrics under the player. The current line stays in the middle and moves with the song. The mouse wheel reads ahead, and a little later it comes back. A click on a line takes the song to it, if the player allows. When the time of each line isn't known, it shows the lyrics standing still, and says so. Can be turned off in `/config`, **Bar and island**, **Song lyrics** |
| Notifications | The ones of every program appear under the bar, on the right, in place of the Windows ones. Click: goes to the program. `×`: dismisses it. With the mouse over them, they wait. The ones with a field or buttons are answered right there. Can be turned off in `/config` |
| Old notifications | `Alt-N`, `Win-A` or the bell of the bar. See [Notifications](#notifications) |
| Numbers | Workspaces |
| Rings | Processor, memory and battery (if there is one). The ring fills up with the number. It changes color with the processor or the memory above 80%, or with the battery running out. The bolt: charging. A click on the processor or on the memory one opens the [processes](#processes), from the one that uses the most to the one that uses the least |
| Network and volume pill | Icon, bar and numbers of each one. The network ones are the response time and what is being downloaded (`↓`) and uploaded (`↑`) per second |
| Globe `23ms` | The quality of the internet. The number is the response time, and the bar combines it with how much it varies and what is lost on the way. It measures every 5 seconds, with a `ping` to 1.1.1.1. If nothing comes back, it becomes `down`. Where the network doesn't allow measuring, or with the measurement turned off in `/config`, it shows `ok`. Without internet, it becomes `NO INTERNET`, `DISCONNECTED` or `SIGN IN TO NETWORK` (when the network asks for a sign-in in the browser). Click, or `/network` in the spotlight: opens the [quick panel](#quick-panel) |
| Volume | Click: mixer, with the volume of each program. Mouse wheel: volume. Right button: mute |
| Microphone and camera | Only appear while a program uses one of them, with its name. Click the microphone: mutes it, and the icon is crossed out; another click turns it on again. Click the camera or the name: opens the panel with [what is using them](#microphone-and-camera). Can be turned off in `/config`, **Bar and island** |
| `⏻` | Lock, sleep, sign out, restart or shut down. What closes programs asks again |
| The opening | When Metal opens, the dot of the logo comes big in the middle of the screen: a planet of metal that gets as hot as molten iron, melts, runs and cools down as `metal.`. It has no background, and the mouse goes through it. Then come the bar, the dock and the island. Metal loads in the meantime. It does not show while a game is in full screen, nor when Windows shows no animations. Turn it off in `/config`, **Motion**, **Opening animation** |
| Changing workspaces | The monitor becomes a block of metal: it moves back, turns, and returns with the other workspace on the face beside. A higher number comes from the right, a lower one from the left. Only the monitor that changed turns, and the windows are already in place when it stops. It does not show in games, nor when Windows shows no animations. It needs Windows 10 2004 or newer. Turn it off in `/config`, **Motion**, **Cube between workspaces** |
| `Alt-Tab` | A tap goes back to the last window. With `Alt` held, the windows leave their places and land in a grid, each with its live picture, its program and the number of its workspace, and a drop of liquid metal runs to the picked one. `Tab` and `Shift-Tab` or the arrows pick; what you type searches by program, title or workspace; letting `Alt` go, `Enter` or a click goes to it, and `Esc` gives up. In `/config`, **Motion**, **Alt+Tab**, it can also be a strip in the middle of the screen, or the one from Windows. With an administrator's program in front it is always the one from Windows |
| The mouse pointer | Of liquid metal too, in the accent color, if you turn on **Metal pointer** in `/config`, **Motion**. The arrow melts into the hand over a link, and back. While something loads it is the dot of the logo: a small planet with its ring turning. Without **Moving metal**, the arrow and the hand change at once. It follows the pointer size of Windows. Programs that draw their own pointer keep it. The ones of Windows come back when metal closes, also if it crashes |
| Keys on the screen | The keycaster: shows the last keys you pressed in a corner of the screen, each one of liquid metal in the accent color. For recording or presenting. It comes turned off: turn it on with `/keycast` in the spotlight or in `/config`, **Keycast**, where you also choose the corner, the size, how long they stay, how many lines of history and whether it only shows shortcuts. It is on the main monitor, the mouse goes through it, and pressing again counts: `Ctrl Z ×3`. Nothing is kept in a file. What you type in a password field is not shown, if the program tells Windows that it is a password: not all of them do, the terminal for one does not |
| Accents of a held letter | As on a Mac: hold `a` and `á ã à â ª ä å æ` appear over the text, each with a number, in the order of a Mac in Portuguese. The number changes the letter; `←` `→` and `Enter` do too. `Esc`, or typing on, leaves the letter as it was. It works for `a e i o u c n`, and `Shift` brings the capital ones. It comes turned off: turn it on with `/accents` in the spotlight or in `/config`, **Keycast**. While it is on, these letters do not repeat where text is written. In games, password fields and programs that do not tell Windows where the text is, like Neovide, the key still repeats |
| Live captions | Writes what you say on the screen while you say it, in letters of liquid metal, with the translation below. Turn them on and off with `Alt-Shift-t`, `/captions` in the spotlight or in `/config`, **Captions**, where you also choose the spoken language and the one to translate to, the size, and whether it listens to the microphone or to what the computer plays, for a video or a meeting. They come turned off, and are always off when metal opens. Everything runs on this computer. The models do not come with metal: see [Captions](#captions) |
| `▴` | Shows the Windows taskbar, with the icons beside the clock |
| Liquid metal windows | Minimized by its own button, by the dock or by `Alt+M`, a window melts and runs into its icon in the dock. By the dock it comes back the same way. Maximized by its button or by `Alt+T`, and in full screen by `Alt+F`, it stretches to its new size. `Win+↓`, `Win+D`, F11 and a double click on the title keep the animation of Windows. Turn it off in `/config`, **Motion** |
| Sliding windows | When windows change places or sizes (one opens, closes, floats, or a shortcut moves it), they glide there instead of jumping. What glides is what Windows shows of them, live, and the real ones are already in their places: a click goes to the right one. Turn it off in `/config`, **Motion**, **Sliding windows**. It also stays off when the animations of Windows are off |
| Metal buttons | The three buttons of the window in focus become drops of liquid metal in the accent color. Under the mouse the drop grows, and the one to close turns red. The click goes to the real button. It comes turned off: turn it on in `/config`, **Motion**, **Metal buttons**. Programs that draw their own and do not tell Windows where they are keep theirs |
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

While a game is in front, metal's shortcuts are the game's too, including `Alt-Space`. To get out, `Alt-Tab`, which there is the one from Windows. In a browser or player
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
- To have a shortcut: in `/config`, **Shortcuts**, click the `+` of **Mute the microphone**. It comes without keys, and whoever already had a `keys.txt` needs to add a line to it, such as `alt+b = mic`. Like the others, it only works while metal arranges the windows. With nothing using the microphone, the bar shows for 3 seconds how it ended up

## Notifications

The ones that came before are in a list, by program, with the newest first. It opens with `Alt-N`, `Win-A`, the bell of the bar or `/notifications` in the spotlight. The bell gets a color when there is one you have not seen there yet.

- **Answering**: click the field, type and `Enter`. It works in the list and in the notification that has just appeared, which waits while you type. `Esc` leaves the field. If the program does not get it, the text stays there to try again
- **In the list**: `↑` `↓` choose, `Enter` opens, `→` answers, `Delete` dismisses. The `×` of the name of the program dismisses all of its own, and **Clear all** asks first
- It is the same list as the one of Windows: what leaves one leaves the other. It also works with the notifications of metal turned off in `/config`
- The field only appears when the program sends the notification through Windows, with a field to answer in, and tells Windows who hears it. The ones a program draws in a window of its own, as Teams may do, do not go through Windows, and metal does not see them
- The shortcuts only work while metal arranges the windows, and change in `/config`, **Shortcuts** (`notices` in `keys.txt`). Whoever already gave one of them another use keeps theirs

## Mixer

The sound of each program, in liquid metal over the screen, that moves with what is playing. It opens with `Alt-V` or `/mixer` in the spotlight. The volume on the bar still opens the small mixer.

![The mixer: two programs that play, as icosahedrons of metal, and two in silence](docs/mixer.png)

- **Lava lamp**: each program is a ball. The volume is how big it is, and the ones that play louder pulse, get hot and go up. The bass stretches them, the beat hits them, and they swing like jelly. The treble throws sparks
- **Solids of Plato**: in the lamp, who plays turns into one of them, by the part of the sound that stands out, from low to high: cube (up to 120 Hz), icosahedron (up to 400), octahedron (up to 1400), tetrahedron (up to 5000) and dodecahedron. The part is of all the sound of the computer, so the ones that play together have the same shape. In silence they are round again
- **Dancing pool**: each program is a column that comes out of the pool, as high as its volume. The surface moves with the bass at the left, the voices in the middle and the treble at the right, and the beats throw drops
- The style, and how much extra color it has (**Psychedelia**), are in `/config`, **Mixer**
- Wheel or drag over a program: volume. Click: mute. Outside of them the wheel changes the volume of the computer, and a click closes. On the keyboard, `←→` chooses, `↑↓` changes the volume, `Enter` mutes and `Esc` closes
- Up to 8 programs are shown. With more, the ones that played last
- Metal only hears the sound while the mixer is open. It measures it and throws it away: nothing is recorded, and nothing leaves the computer
- With **Moving metal** turned off, or without animations in Windows, it stands still, and does not hear
- `Alt-V` only works while metal arranges the windows, and changes in `/config`, **Shortcuts** (`mixer` in `keys.txt`). Whoever already gave it another use keeps theirs

## Processes

What each open program uses, in charts of liquid metal over the screen. It opens with `Alt-K`, or with a click on the processor ring or on the memory one. `/processes` in the spotlight shows only the list and filters it.

- **CPU at the left, RAM at the right**: each piece is one of the four programs that use the most, and the grey one is all the others. The thin ring around is the total of the computer. Below, the last seconds. A program has the same color on both sides
- **In the middle**, the list and the bubbles of the ones that can be closed. A click on a piece, a name or a bubble chooses the program in the list
- Screens less than 1180 points wide only get the list. The metal only flows while it is open, and stops with **Moving metal** turned off in `/config`
- `Alt-K` only works while metal arranges the windows, and changes in `/config`, **Shortcuts** (`programs` in `keys.txt`). It was a second shortcut for moving the focus up, which is still on `Alt-↑`. Whoever already gave it another use keeps theirs

- One line for each program: the many processes of a browser count together. The ones without a window are dimmer
- **Processor**: the part of the whole computer it used in the last second, as in the Task Manager. The total at the top is the one of the ring
- **Memory**: what is only its own (the private working set), the same number as in the Task Manager. The sum isn't the total of the ring, which includes what programs share and what belongs to Windows itself
- **Close** (`×` or `Delete`) asks its windows to close, and it can still ask whether to save. With many windows, it asks again. If it stays open, or if it has no window, you can force it: it asks again, and what wasn't saved is lost
- Metal, the services and what Windows needs to work can't be ended. Programs opened as administrator are protected by Windows, and the line says so
- While the mouse is on the list, or a program is chosen, nothing changes places. The ones that close stay dimmed until you let go

With the keyboard: `↑↓` chooses, `Enter` goes to its window, `Delete` closes, `←→` changes the order. `Esc` closes it. It only measures while the list is open, once a second.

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

## Windows

Metal arranges the windows by itself. To turn it off: `/config`, **Windows**, **Arrange the windows**. `/windows` in the spotlight does the same, and `Alt-Shift-e`
only turns it off. Without it there are no workspaces and no window shortcuts, and each one stays where you put it; the bar, the dock and the rest go on.
The choice stays in `metal.json` (`"tiles": false`).

The shortcuts are in `keys.txt`, which starts [like this](src/keys.en.txt), and there are two ways to change them, which edit the same file:

- In `/config`, section **Shortcuts**: click the keys and press the new ones, or the `+` to add another. If they already belong to another action, it asks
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

## Captions

The models are in `%LOCALAPPDATA%\Metal\captions`, and for now are put there by hand (about 2 GB):

- `engine\`: `sherpa-onnx-c-api.dll` and the `onnxruntime*.dll`, from [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx/releases) **1.13.8**, `win-x64-shared-MT-Release-no-tts`. It has to be this version
- `speech\`: `encoder`, `decoder` and `joiner` (`.int8.onnx`) and `tokens.txt`, from `sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11`, of the models of the same project
- `translator\`: `llama-server.exe` and the `.dll` files of [llama.cpp](https://github.com/ggml-org/llama.cpp/releases), `win-vulkan-x64`
- `translator.gguf`: [Hy-MT2-1.8B-Q4_K_M](https://huggingface.co/tencent/Hy-MT2-1.8B-GGUF)

Without the last two the captions work, and are not translated. The speech uses the processor, and the translation the graphics card, with about 1.3 GB. The first translation on a computer may take half a minute. With a very busy processor they are late. The shortcut, as the others, only works while metal arranges the windows.

## Privacy

Metal doesn't collect data and has no telemetry. What leaves the computer:

- A `ping` to 1.1.1.1 (Cloudflare) every 5 seconds, when there is internet, to measure the quality. To turn it off: `/config`, **Bar and island**, **Measure the internet (ping)**
- A question to the GitHub API when it opens and every 3 hours, when there is internet: which is the latest version. It only carries the version of your metal, in the `User-Agent`. If there is a new one, it is downloaded from there. To turn it off: `/config`, **Update**, **Update by itself**
- With the lyrics open on the island, the title, the artist, the album and the length of the song go to [LRCLIB](https://lrclib.net), which keeps the lyrics. Just listening sends nothing. The lyrics stay in memory, and are gone when metal closes. To turn it off: `/config`, **Bar and island**, **Song lyrics**
- What you search for with `/yt` goes to YouTube, with the language of metal (English and the United States, or Portuguese and Brazil), and with `/sp` to Spotify. Only when you use them
- When you type a currency conversion, a request for the table of rates to [frankfurter.dev](https://frankfurter.dev), at most every 6 hours. It is always the same request, for the whole table: neither the amount nor the currencies leave here. The last one stays in `%LOCALAPPDATA%\Metal\rates.json`
- What you search for and open with `/stremio` goes to Stremio and to the addons you installed. In a torrent, the others downloading it see your internet address, and you send them parts of the video while you watch
- If you choose Neovim in the installer, its programs come from GitHub, nodejs.org, npm and hpjansson.org, and each one is checked. After that, the TypeScript completion may look in npm for the types of the packages that a project uses

The titles of the windows, the notifications and the files the search finds stay in memory and go nowhere. So does what uses the microphone and the camera: metal
only opens the microphone when you record the screen with it or turn the captions on, never the camera, and only keeps, in `%LOCALAPPDATA%\Metal\mic.json`, which microphones it muted.
Screenshots only go to the clipboard, and to a file if you click to save. The Windows history (`Win-V`), if it is on, keeps what is copied and may sync it.

Screen recordings stay on the computer, in the Videos folder. The microphone is only in them with `Alt-Shift-m`.

The mixer hears what the computer plays only while it is open, to move with the sound. None of it is kept or leaves here.

The captions listen and translate without the internet. What is said stays in memory for the seconds that it is on the screen, and goes to no file.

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
- `src/bar.rs`, `src/dock.rs`, `src/spot.rs`: what you see. `src/gauge.rs`, `src/gauge.wgsl`, `src/meter.wgsl`, `src/dial.wgsl`: the rings, the little bars and the gyroscope of the bar. `src/logo.rs`, `src/logo.wgsl`: the logo. `src/intro.rs`, `src/intro.wgsl`: the opening, with the same letters (`src/letters.wgsl`). `src/studio.wgsl`: what it and the gyroscope share. `src/look.rs`: colors and text
- `src/place.rs`: where the bar and the dock go, and what is left for the windows. `src/tile.rs`: the icons of the dock, all in the same shape
- `src/island.rs`: the island, in a window over the bar. `src/live.rs`: what it tells, with the volume. `src/media.rs`: what is playing, in any program that talks to Windows. `src/timer.rs`: the timer
- `src/lyrics.rs`: the lyrics of the song, from LRCLIB: what to ask, which answer fits and the time of each line. `src/verses.rs`: how they look on the island
- `src/notices.rs`: the list of the notifications that came before, and the field to answer in. `src/answer.rs`: the buttons and the field of each notification, and how the answer gets to the program
- `src/toasts.rs`: the notifications, and how Windows stays quiet: Focus Assist goes to "Alarms only" while metal is open. Whoever already uses Focus Assist still sees none
- `src/shot.rs`: the screenshot, from the shortcut to the file. `src/still.rs`: the frozen screen, with the choice and the magnifier. They are plain Windows windows, without Rune, to open at once. `src/words.rs`: the text of the screenshot, read by the recognition of Windows. `cargo test reads_for_real -- --ignored` tests it
- `src/record.rs`: the screen recorder, with the encoder of the graphics card through Media Foundation. `src/grab.rs`: the screen and the mouse, without leaving the card. `src/sound.rs`: the sound. There is only a new picture when something in the area changes, up to 60 per second. A window is recorded where it was: if it moves away, the recording does not follow it
- `src/melt.rs`: the picture of a window that melts or stretches over it. `src/melt.wgsl`: into the dock. `src/swell.wgsl`: from one size to another
- `src/menu.rs`: the menu of the right button in the dock. `src/pins.rs`: what was kept or removed with it
- `src/yt.rs`: the YouTube search, the thumbnails and mpv
- `src/sp.rs`: the Spotify search. What plays is another program, `sp.exe`
- `src/system.rs`: the list of the Windows settings and tools the spotlight knows
- `src/stremio.rs`: the movies, the addons and the Stremio server
- `src/net.rs`: the internet, Wi-Fi and Bluetooth. `src/radios.rs`: what turns the two on and off. `src/quick.rs`: the quick panel
- `src/privacy.rs`: what uses the microphone and the camera, the notice in the bar, the panel and the mute
- `src/procs.rs`: measures the open programs, with a single question to Windows, and closes or ends one. `src/tasks.rs`: their list, in the panel and in the spotlight
- `src/lava.rs`: the mixer over the whole screen. `src/lava.wgsl`: the lava. `src/pool.wgsl`: the pool. `src/rave.wgsl`: what both share. `src/pulse.rs`: who hears, and finds the bass, the treble and the beats. `cargo run -- --mixer out.txt pool` opens it for some seconds and tells what it heard
- `src/mixer.rs`, `src/panel.rs`: the volume of the programs, and the panel of the mixer, the power and the settings
- `src/colors.rs`: the math of colors, and text that can be read over any of them. `src/fonts.rs`: the installed fonts
- `src/themes.rs`: the themes, and the color of the bar. `src/frost.rs`: the glass of Frosted
- `src/update.rs`: asks GitHub whether there is a new version, downloads it, checks it and calls the installer when it opens
- `src/settings.rs`: the settings of `/config`, and how they are saved
- `src/corners.rs`, `src/frames.rs`: the round corners and the border of the window in focus
- `src/metal.rs`: the liquid metal. It only moves for a few seconds, when something happens or the mouse goes over it
- `src/slide.rs`: the windows that glide to their new places. `cargo run -- --slide folder` makes three windows of its own do it and keeps what was seen
- `src/buttons.rs`: the metal buttons over the ones of the window in focus. `cargo run -- --buttons folder` shows them on a window of its own and keeps what was seen
- `src/switch.rs`: `Alt-Tab`: the keyboard, the list, the search and the place of each window. `cargo run -- --switch folder` opens it once, without changing windows, and keeps what was seen; with `strip` at the end, it is the strip
- `src/flight.rs`, `src/drop.wgsl`: how it looks: the live pictures, the flight and the drop of metal
- `src/cube.rs`, `src/cube.wgsl`: the block that turns between workspaces. `cargo run -- --cube folder` turns the main monitor once, without changing anything, and keeps what was seen
- `src/pointer.rs`: the mouse pointers, and how Windows is given them. `cargo run -- --pointer pointer.png 128` draws all of them, and `cargo test melts_for_real -- --ignored` changes yours for some seconds
- `src/accents.rs`: the accents of a held letter. `cargo run -- --accents accents.txt` holds some in a window of its own and tells what was written
- `src/cast.rs`: the keycaster, and who hears the keyboard for it. `src/cast.wgsl`: the key. `cargo run -- --cast keys.txt` presses some and tells what was shown
- `src/captions.rs`, `src/captions.wgsl`: the captions, and their letters of metal. `src/ears.rs`: who hears and translates, in a process of its own (`metal --ears`) that only exists while they are on. `cargo run -- --captions sound.f32 out.txt` captions a file (samples of 32 bits, mono, 16 kHz) without opening the microphone, and tells what was shown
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
    cargo run -- --window lava --scene lava --size 1280x720 --snap lava.png
    cargo run -- --window lava --scene poca --size 1280x720 --snap poca.png
    cargo run -- --window config --scene config --size 1280x800 --snap config.png
    cargo run -- --window config --scene config-busca --size 1280x800 --snap config-busca.png
    cargo run -- --panel
    cargo run -- --window config --scene janelas --size 1280x800 --snap config-janelas.png
    cargo run -- --window config --scene dock --size 1280x800 --snap config-dock.png
    cargo run -- --window config --scene atualizar --size 1280x800 --snap config-atualizar.png
    cargo run -- --window bar-0 --scene atualizar --size 1920x32 --snap barra-atualizar.png
    cargo run -- --window config --scene fonte --size 1280x800 --snap config-fonte.png
    cargo run -- --window config --scene atalhos --size 1280x800 --snap config-atalhos.png
    cargo run -- --window panel --scene rapido --snap rapido.png
    cargo run -- --window panel --scene rapido-sem --snap rapido-wifi.png
    cargo run -- --window panel --scene rapido-notebook --snap rapido-notebook.png
    cargo run -- --window charts --scene processos --snap processos.png
    cargo run -- --charts
    cargo run -- --intro
    cargo run -- --window intro --at 1.7 --snap opening.png
    cargo run -- --window cube-0 --scene cubo-meio --size 1920x1080 --snap cube.png
    cargo run -- --window charts --scene processos-memoria --snap processos-memoria.png
    cargo run -- --window spot --scene processos --snap processos-busca.png
    cargo run -- --window bar-0 --scene privacidade --size 1920x32 --snap barra-privacidade.png
    cargo run -- --window bar-0 --scene privacidade-mudo --size 1920x32 --snap barra-mudo.png
    cargo run -- --window panel --scene privacidade --snap privacidade.png
    cargo run -- --window menu --scene janelas --snap menu.png
    cargo run -- --window island-0 --scene aberta --snap ilha.png
    cargo run -- --window island-0 --scene letra --snap letra.png
    cargo run -- --window island-0 --scene letra-sem-tempo --snap letra-parada.png
    cargo run -- --window island-0 --scene letra-nenhuma --snap sem-letra.png
    cargo run -- --window toasts --scene cheia --snap notificacoes.png
    cargo run -- --window panel --scene notificacoes --snap central.png
    cargo run -- --window toasts --scene foto --snap foto-aviso.png
    cargo run -- --shot foto.png arrastar
    cargo run -- --shot foto-clara.png janela Claro
    cargo run -- --shot foto-texto.png texto
    cargo run -- --shot foto-dois-monitores.png dois

To measure the screenshot on this computer, without showing, keeping or copying anything:

    cargo test how_long -- --ignored --nocapture

To record a test window for some seconds, read the files again and measure the processor:

    cargo test records_for_real -- --ignored --nocapture

To test the windows with some of its own, without closing the metal in use. It waits for 45 seconds with nobody at the computer, and stops if someone comes back:

    cargo run -- --tiles result.txt

To see whether everything gets out of the way of a game, with a window that looks like one:

    cargo run -- --game result.txt

To see only the dock for some seconds, with your programs, without closing the metal in use (side, size, zoom):

    cargo run -- --dock bottom 48 60

## License

[MIT](LICENSE). The licenses of what goes inside the program are in `THIRD-PARTY.txt`, in the folder where it is installed.
