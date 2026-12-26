<div align="center">

<img src="src-tauri/icons/128x128@2x.png" width="120" alt="Baymax icon" />

# Baymax Desktop Pet

**A 3D Baymax that lives on your Windows desktop.**<br/>
Rust core · WebGL character · local-first by design

![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=flat-square&logo=windows&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square&logo=tauri&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-core-000000?style=flat-square&logo=rust&logoColor=white)
![React](https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=black)
![Three.js](https://img.shields.io/badge/Three.js-3D-000000?style=flat-square&logo=threedotjs&logoColor=white)
![TypeScript](https://img.shields.io/badge/TypeScript-strict-3178C6?style=flat-square&logo=typescript&logoColor=white)
![Installer](https://img.shields.io/badge/installer-~6%20MB-8A2BE2?style=flat-square)
![Offline](https://img.shields.io/badge/network-off%20by%20default-2EA44F?style=flat-square)

</div>

---

## ✨ Features

| Feature | What it does |
|---|---|
| 🤖 **Real 3D character** | Transparent, always-on-top window. Clicks pass through the empty space around him. |
| 🛡️ **Armour transformation** | 22 separate armour pieces fly in and lock on, then fly off in reverse. |
| 👋 **Animations** | Hop, wave, sleep (with little "z"s), three sizes. |
| 💬 **AI chat** *(optional)* | Talk to him through Google Gemini using your own key. He can wave, sleep, suit up or resize on request. |
| ⏱️ **Screen time** *(opt-in)* | How long your screen is on today and which apps you use most. |
| 📊 **AI usage** | Live Claude Code token counts from its local logs, plus Baymax's own chat tokens. |
| 👀 **Quick glance** | Rest the cursor on him for 3 s: a bubble shows today's screen time and tokens. |

## 🎮 Controls

| Input | Action |
|---|---|
| `Click` | Hop |
| `Double-click` | Armour on / off |
| `Hover 3 s` | Glance bubble |
| `Right-click` | Menu: Chat · Screen time & AI usage · Armour · Wave · Sleep · Size · Hide · Exit |
| `Drag` | Move him anywhere |

The same menu lives on his tray icon. Only one Baymax runs at a time.

## 🚀 Install

1. Download `Baymax Desktop Pet_x.y.z_x64-setup.exe` from [Releases](../../releases), or build it yourself (below).
2. Windows shows **"Windows protected your PC"** because the installer isn't signed: **More info → Run anyway**.
3. Open **Baymax Desktop Pet** from the Start menu.

> [!NOTE]
> PCs with **Smart App Control** turned on block unsigned apps, including this one.

Check your download against the SHA-256 published with each release:

```powershell
Get-FileHash ".\Baymax Desktop Pet_0.1.0_x64-setup.exe" -Algorithm SHA256
```

## 🏗️ Architecture

```mermaid
flowchart LR
    subgraph UI["WebView2 pages · React + TypeScript"]
        Pet["🤖 Pet<br/>Three.js / R3F"]
        Chat["💬 Chat"]
        Usage["📊 Screen time &<br/>AI usage"]
        Glance["👀 Glance bubble"]
    end

    subgraph Core["Rust core · Tauri 2"]
        IPC{{"Permission-gated<br/>commands"}}
        Hit["Click-through &<br/>hover tracking"]
        Track["Screen-time<br/>tracker"]
        Reader["Claude Code<br/>log reader"]
        AI["Gemini client"]
    end

    Pet & Chat & Usage & Glance --> IPC
    IPC --> Hit & Track & Reader & AI
    Track --> Files[("Local JSON<br/>%APPDATA%")]
    AI --> Vault[("Windows<br/>Credential Manager")]
    AI -. "HTTPS, only when you chat" .-> Gemini(["Google Gemini API"])
    Reader -. "read-only" .-> Logs[("~/.claude/projects")]
```

Each page can call only the commands granted in its own capability file (`src-tauri/capabilities/*.json`). The pages themselves can't reach the network, the file system or other programs.

## 🔒 Privacy & security

- **Offline by default.** No account, no telemetry, no ads. The only connection is to Google's Gemini service, and only after you add your own key and send a message.
- **Your key** is stored in Windows Credential Manager, never in a file, and can't be read back by any page.
- **Screen time is off until you turn it on.** It records program names and minutes only, never window titles, page names or what's on screen. It keeps 7 days on your PC; **Delete history** wipes it.
- **Claude Code logs** are read only for token numbers while the usage window or bubble is on screen. Conversations are never stored, shown or sent.
- It can't read your keyboard, clipboard or screen, and can't start other programs.

> [!WARNING]
> On Google's **free** Gemini plan, Google may use what you type to improve its products, and people may read it. Don't type passwords or private details into the chat.

📄 Full audit: findings, fixes, test record and open items in [docs/SECURITY-REVIEW.md](docs/SECURITY-REVIEW.md).

## 🛠️ Build from source

**Needs:** [Node.js](https://nodejs.org) 20+ · [Rust](https://rustup.rs) · Visual Studio C++ Build Tools

```powershell
npm install
npm run tauri dev      # run in development
npm run installer      # build the installer (strips personal paths, prints SHA-256)
npm run test:rust      # Rust unit tests
npm run audit:all      # npm + cargo vulnerability audit
```

> [!TIP]
> Use `npm run installer`, not `tauri build`: it removes your Windows user-folder path from the program and stops the build if any personal path is left in it.

<details>
<summary><b>📁 Project layout</b></summary>

```text
src/                    React + TypeScript pages
├─ components/          3D pet (Three.js / React Three Fiber)
├─ chat/                chat window
├─ usage/               screen time & AI usage window
├─ glance/              hover bubble
└─ services/            calls into the Rust core
src-tauri/
├─ src/                 Rust core: windows, menu, tray, click-through,
│                       screen time, log reader, Gemini client, settings
├─ capabilities/        per-window permission files
└─ icons/               app and installer icons
public/models/          Baymax 3D model (.glb)
docs/                   security review
```

</details>

## 🗺️ Roadmap

- [x] Desktop pet: drag, click-through, tray icon
- [x] Armour assembly / disassembly, wave, sleep, sizes
- [x] AI chat with Gemini and a token meter
- [x] AI usage window (Claude Code)
- [x] Screen time (opt-in) and the glance bubble
- [ ] Helpful actions with an "Allow?" prompt each time (open an app, timers, system status)
- [ ] System monitor bubble (CPU, memory, battery)
- [ ] Remembered position, optional start with Windows

## ⚖️ Disclaimer

Unofficial, non-commercial fan project. Baymax and Big Hero 6 are trademarks and copyrights of Disney. This project is not affiliated with, sponsored by or endorsed by Disney.
