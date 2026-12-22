<div align="center">

<a href="https://digitaldanis.github.io/reelhand/"><img src="assets/demo.webp" alt="Reelhand demo: a reel is shared in a chat with an AI agent, which builds a website from it that you can draw on" width="100%"></a>

# Reelhand

### Send Instagram Reels and TikToks to your AI agent.<br>It watches them and builds what you ask for.

[![CI](https://img.shields.io/github/actions/workflow/status/digitaldanis/reelhand/ci.yml?branch=main&style=for-the-badge&label=tests&labelColor=1C1512&color=FF5130)](https://github.com/digitaldanis/reelhand/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/digitaldanis/reelhand?style=for-the-badge&labelColor=1C1512&color=FF5130)](https://github.com/digitaldanis/reelhand/releases/latest)
[![Platforms](https://img.shields.io/badge/Windows_·_macOS_·_Linux-1C1512?style=for-the-badge)](#-install)
[![License](https://img.shields.io/badge/license-MIT-FF5130?style=for-the-badge&labelColor=1C1512)](LICENSE)

**[Website](https://digitaldanis.github.io/reelhand/)** · **[Play with what it built](https://digitaldanis.github.io/reelhand/life.html)** · **[Install](#-install)** · **[Questions](#-questions)** · **[Deutsch](README.de.md)**

</div>

You scroll. You see something great. You think *"I want that"*, save it, and never look at it again.

**Now you share it with your agent, like you would with a friend.** Reelhand gives **Claude Code**, **ChatGPT (Codex)** and **Gemini (Antigravity)** an inbox for videos. Your agent watches the reel, tells you what it saw, and when you write *"can you build me this?"*, it opens a new chat and builds it on your computer.

The animation above is a real run with shortened messages. From the clip to a finished website: **2 minutes 6 seconds**. Making it orange: **25 more**.

## 💡 Things to send it

| You see | You write |
|---|---|
| 🎨 a website with a crazy animation | *"build this for my portfolio"* |
| 🧮 a spreadsheet trick | *"make me that file with my categories"* |
| 🛠️ "5 tools you need to know" | *"which of these are worth it? install the best one"* |
| 🍜 a recipe that flies by in 20 seconds | *"write it down, for four people"* |
| 🎮 a tiny game | *"I want this, but with my cat"* |
| 🤔 a bold claim | *"is that true?"* |
| nothing, just the video | It tells you what is in it and waits. |

## ✨ What you get

- **It really watches.** Contact sheets of the whole clip, sharp single frames for small text, the caption and, [if you like](docs/speech.md), every spoken word.
- **Every idea gets its own chat**, with its own folder. Send three videos and *"mix these"*, and they land in one.
- **Keep talking.** *"Make it orange"* continues the same chat. Reply to an old message to go back to that one.
- **Pictures come back.** Over Telegram, your agent sends screenshots and files to your phone.
- **Finish at your desk.** `reelhand open 3` continues the chat in your agent's own interface.
- **Your plan, your computer.** No extra subscription, no Reelhand account, no server, no telemetry.
- **Small and fast.** One 8 MB program, written in Rust.

## 🚀 Install

You need [ffmpeg](https://ffmpeg.org/download.html), [yt-dlp](https://github.com/yt-dlp/yt-dlp#installation) and one agent you are [signed in to](docs/agents.md).

**Windows** (PowerShell)

```powershell
winget install Gyan.FFmpeg yt-dlp.yt-dlp
irm https://raw.githubusercontent.com/digitaldanis/reelhand/main/install.ps1 | iex
```

**macOS**

```sh
brew install ffmpeg yt-dlp
curl -fsSL https://raw.githubusercontent.com/digitaldanis/reelhand/main/install.sh | sh
```

**Linux**: install ffmpeg and a current yt-dlp, then run the same `curl` line.

<details>
<summary>Other ways</summary>

Download a file from the [releases](https://github.com/digitaldanis/reelhand/releases/latest), or build it with Rust 1.89 or newer:

```sh
cargo install --git https://github.com/digitaldanis/reelhand --locked
```

</details>

**Try it right away**, without setting up a messenger:

```sh
reelhand try "https://www.tiktok.com/@…/video/…" "build me this"
```

**Then connect your phone:**

```sh
reelhand init    # asks a few questions
reelhand run     # leave this running
reelhand pair    # in a second terminal: shows a code, send it to your agent
```

## 📱 Where you can share from

| | How it works | Setup |
|---|---|---|
| **Instagram** | Your agent gets its own account. Send it reels as a direct message. | [10 minutes](docs/instagram.md) |
| **Telegram** | Your agent is a bot. Share to it from TikTok, YouTube Shorts, Instagram, X, Reddit and more. | [2 minutes](docs/telegram.md) |

## 🤖 Which agents it works with

| | Program | Notes |
|---|---|---|
| **Claude** | Claude Code | |
| **ChatGPT** | Codex CLI | runs in its workspace sandbox |
| **Gemini** | Antigravity CLI | runs in its terminal sandbox |
| **Your own** | any command line program | [three lines of config](docs/agents.md#your-own-agent) |

Switch at any time by writing `/agent chatgpt`.

## 🔍 How it works

```mermaid
flowchart LR
  P["📱 You"] -->|"reel + message"| R{"Reelhand"}
  R --> W["👀 Watch<br/>frames · speech · caption"]
  W --> A["🤖 Your agent<br/>Claude · ChatGPT · Gemini"]
  A --> F["📁 Its own folder<br/>on your computer"]
  F -->|"answer + screenshot"| P
```

Reelhand asks Instagram and Telegram for new messages, so it runs at home behind any router. [All the details](docs/how-it-works.md)

**In the chat:** `/chats` · `/use 3` · `/new …` · `/agent …` · `/skip` · `/status` · `/stop`

## 🔒 Is it safe?

An agent that builds things can run commands on your computer. This is how it is kept in check:

- **Strangers get silence** until they send a one-time code that you created.
- **Watching is read-only.** Describing a video never runs a command with the built-in agents.
- **Building stays inside your agent's own protection**, such as Codex's sandbox or Claude's auto mode.
- **Videos are not trusted.** Instructions hidden in a caption are marked as material, not as orders. That lowers the risk, it does not remove it.
- **Reelhand never sees your agent's login.** It starts the official program.

Please read [Security](docs/security.md) once before you leave it running.

## ❓ Questions

<details>
<summary><b>Can Claude watch Instagram Reels and TikToks?</b></summary>

Not by itself. Reelhand downloads the video and turns it into pictures and text that Claude Code can read. ChatGPT and Gemini work the same way.
</details>

<details>
<summary><b>Why can't I DM it on TikTok?</b></summary>

TikTok only opens its messaging API to business accounts, and not in the EU, the UK or Switzerland. Share the TikTok to Telegram instead, it takes the same two taps.
</details>

<details>
<summary><b>Can my Instagram account get banned?</b></summary>

Reelhand uses Meta's official messaging API and a separate account for your agent. It never asks for a password and does not pretend to be a phone.
</details>

<details>
<summary><b>Does my computer have to be on?</b></summary>

Yes. Everything is built there. A small home server or an always-on PC works well.
</details>

<details>
<summary><b>What does it cost?</b></summary>

Nothing. Your agent uses the plan you already have, and watching a video counts towards its limits.
</details>

## 🚦 Status

Reelhand is young. This is what has been tried so far:

| | |
|---|---|
| Watching TikTok and Instagram links, building and changing things with Claude Code on Linux | ✅ used for real |
| Conversations, pairing, stopping, video processing on Windows, macOS and Linux | ✅ tested automatically |
| Telegram and Instagram inboxes, Codex, Antigravity | 🧪 built from the official documentation, not yet tried with real accounts |

Tried one of the 🧪 parts? [Tell me how it went](https://github.com/digitaldanis/reelhand/issues/new/choose), good or bad.

## 🤝 Join in

A new messenger or agent is one file. [CONTRIBUTING.md](CONTRIBUTING.md) shows where. Built something from a reel? Show it in the [discussions](https://github.com/digitaldanis/reelhand/discussions).

**If you have ever saved a reel and never done anything with it, leave a ⭐.** It helps others find this.

<sub>[MIT](LICENSE). Only download and reuse what you are allowed to. Not affiliated with Meta, TikTok, Telegram, Anthropic, OpenAI or Google.</sub>
