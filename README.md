# Baymax Desktop Pet

A small 3D Baymax that lives on your Windows desktop. He stands on top of your other windows, reacts when you click him, waves, sleeps, and suits up in his red armour piece by piece.

He is lightweight (a 5 MB installer), and your clicks pass straight through the empty space around him, so he never blocks the apps underneath.

> **Status:** early version (0.1.0). The desktop pet works. The AI assistant is built and **off by default**; it has been tested against a stand-in service but each user brings their own Gemini API key.

## What he does

- **Sits on your desktop** in a transparent, borderless, always-on-top window. Drag him anywhere.
- **Armour transformation.** 22 separate armour pieces fly in and lock on, and fly off again in reverse.
- **Wave** hello, in both his round form and his armoured form.
- **Sleep.** Eyes closed, head nodding, slow breathing and little "z"s.
- **Three sizes** (Small, Medium, Large). He remembers your choice.
- **Tray icon**, so you can always find him, hide him or close him.
- **Chat with Baymax** (optional). A small chat window, powered by Google's Gemini. He can wave, sleep, put his armour on or change size when you ask.
- **Token meter.** See how many AI tokens the app has used: this session, today and all time.
- **Screen time** (optional, off until you turn it on). How long your screen has been on today and which apps you used most.
- **Quick glance.** Rest the mouse on him for 3 seconds and a small bubble shows today's screen time and token counts.

## Controls

| Action | What happens |
|---|---|
| Click | He hops (and wakes up if asleep) |
| Double-click | Armour on; double-click again for armour off |
| Point at him for 3 seconds | A bubble shows today's screen time and token counts; it goes when you move away or click |
| Right-click | His menu: Chat, Screen time & AI usage, Armour, Wave, Sleep, Size, Show, Hide, Exit |
| Drag | Move him |

The same menu is on his icon in the system tray. To close him, right-click him and choose **Exit Application**.

Only one Baymax runs at a time: opening the app again brings the one that is already running back into view.

## Install

1. Download `Baymax Desktop Pet_x.y.z_x64-setup.exe` from the [Releases](../../releases) page.
2. Run it. Windows will show **"Windows protected your PC"** because the installer is not digitally signed. Click **More info**, then **Run anyway**.
3. Open **Baymax Desktop Pet** from the Start menu.

Requires Windows 10 or 11 (64-bit). PCs with Smart App Control switched on will block unsigned apps, including this one.

Each release lists a SHA-256 fingerprint. To check your download has not been altered:

```powershell
Get-FileHash ".\Baymax Desktop Pet_0.1.0_x64-setup.exe" -Algorithm SHA256
```

## Chat with Baymax (optional)

Right-click Baymax and choose **Chat with Baymax…**. The first time, the window explains what switching the assistant on means and asks for your own Gemini API key.

1. Get a free key from Google AI Studio (`aistudio.google.com/apikey`).
2. Paste it into the chat window and press **Save key and start**.
3. Talk to him. Try "wave at me", "go to sleep", "put your armour on" or "make yourself bigger".

**Settings** in the chat window shows the token meter and lets you change the model, replace the key or remove it. Removing the key switches the assistant off again.

What to know before you switch it on:

- What you type in the chat window is sent to Google's Gemini service, together with the earlier messages of the same chat. Nothing else is sent, and nothing is sent when you are not chatting.
- **On Google's free plan, Google may use what you type to improve its products, and people at Google may read it.** Do not type passwords or private details. (Google's paid plan does not do this.)
- Google's terms (as read in December 2026) say the Gemini API is for people aged 18 or over, and limit use of the free plan in the European Economic Area, Switzerland and the UK. Check Google's current terms for where you live.
- The free plan has usage limits that Google sets per model. When you hit one, Baymax tells you and you can try again later.
- Baymax can only talk and move his own body. He cannot see your screen, open programs or websites, or read your files, whatever he is told.

While Baymax is thinking, the chat shows how many seconds have passed and a **Stop** button. If Google has not answered after 90 seconds the chat says so; choosing a "lite" model in Settings usually answers faster.

## Screen time (optional)

Right-click Baymax, choose **Screen time & AI usage…** and press **Turn on screen time**. From then on Baymax counts, every few seconds:

- how long the screen is on and unlocked today (time while it is off, asleep or locked is not counted), and
- which app is in front, by its name (for example "Google Chrome"), and for how long.

The window shows today's total, your most-used apps and the last 7 days. Pointing at Baymax for 3 seconds shows today's total and your top app.

What it never looks at: window titles (which hold web page and document names), what is on screen, what you type, or what you do inside an app. Apps from the Microsoft Store that run inside a shared Windows host are counted together as "Windows app". The numbers are kept for 7 days in one small file on your PC (`screen_time.json`) and are never sent anywhere; the chat assistant cannot see them. **Turn off** stops counting; **Delete history** removes everything recorded.

## AI usage (optional)

Right-click Baymax and choose **Screen time & AI usage…** to see live token counts:

- **Claude Code**: last hour, today and the last 7 days, and today split by model. Baymax reads these numbers from the log files Claude Code already keeps on your PC (`.claude\projects` in your user folder), and updates them every few seconds while the window is on screen.
- **Baymax's own chat** with Gemini.

Only numbers, the model's name and the time of each reply are taken from those files. The conversations in them are not kept, shown or sent anywhere, and nothing in that folder is changed. Minimising the window pauses the reading; closing it stops the reading. The 3-second bubble also reads them while it is showing. What was read is cleared from memory 10 minutes after neither is on screen.

The numbers are what Claude Code logged on this PC. They are not Anthropic's bill and do not include use on other devices or on the Claude website.

The ChatGPT and Gemini websites are not shown: they give other programs no way to read your usage.

## Safe by design

- **Works offline by default.** No account, no tracking, no ads. The app makes no internet connection at all unless you switch the assistant on with your own key, and then it talks to one address only: Google's Gemini service.
- It cannot read your keyboard, your clipboard or your screen.
- It reads none of your files, with one exception that you choose to look at: the **AI usage** window and the 3-second bubble read token counts from Claude Code's own log files (see above). Nothing from them leaves your PC.
- **Screen time is off until you turn it on.** Then it notes only which program is in front and whether the screen is on, never window titles or contents, and keeps the totals on your PC for 7 days.
- It cannot start other programs.
- Your API key is kept in Windows Credential Manager (protected by your Windows sign-in), not in any of the app's files, and is never shown again after you save it. Use **Remove key** before uninstalling; the uninstaller does not remove it.
- Chats are kept in memory only and are gone when you close the app. Small files are saved: your settings (size, model name, screen time on/off), the token counts, and, if you turn it on, the screen-time totals.
- It reads the mouse cursor position only to tell whether you are pointing at Baymax. The position is never stored or sent anywhere.

The full review, including what was tested and what is still open, is in [docs/SECURITY-REVIEW.md](docs/SECURITY-REVIEW.md).

## Roadmap

- [x] Desktop pet: drag, click-through, tray icon
- [x] Armour assembly and disassembly
- [x] Wave, sleep, three sizes, right-click menu
- [x] **AI assistant** — chat with Baymax, powered by Google's Gemini models
- [x] **Token meter** — see how many AI tokens the app has used
- [x] **AI usage window** — live Claude Code token counts, read from its local log files
- [x] **Screen time** (opt-in) and a 3-second glance bubble
- [ ] Helpful actions with an "Allow?" prompt each time (open an app or website, timers, system status)
- [ ] System monitor bubble (CPU, memory, battery)
- [ ] Remembered position, start with Windows (optional)

No API key is included in this app or in this repository. Never commit your own key.

## Build from source

You need [Node.js](https://nodejs.org) 20+, [Rust](https://rustup.rs) and the Visual Studio C++ Build Tools.

```powershell
npm install
npm run tauri dev      # run in development
npm run installer      # build the installer
npm run test:rust      # run the tests
npm run audit:all      # check dependencies for known vulnerabilities
```

Use `npm run installer` rather than `tauri build`: it removes your Windows user-folder path from the program and stops the build if any personal path is left in it.

## Built with

[Tauri 2](https://tauri.app) and Rust for the desktop shell; React, TypeScript, [Three.js](https://threejs.org) and React Three Fiber for the 3D character.

## Disclaimer

This is an unofficial, non-commercial fan project. Baymax and Big Hero 6 are trademarks and copyrights of Disney. This project is not affiliated with, sponsored by or endorsed by Disney.
