<p align="center"><img src="assets/banner.png" alt="Reelhand: send a reel, get it for real" width="100%"></p>

<p align="center">
  <a href="https://github.com/digitaldanis/reelhand/actions/workflows/ci.yml"><img src="https://github.com/digitaldanis/reelhand/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-FF5130" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/built%20with-Rust-1C1512" alt="Built with Rust">
</p>

You scroll, you see something great, you think "I want that". Now you share it with your agent like you would with a friend.

**Reelhand** gives your AI agent an inbox for videos. DM it an Instagram reel, a TikTok or a Short. It really watches the video and tells you what it saw. Write "can you build me this?" and it opens a new chat, builds it on your computer and sends you a screenshot.

It works with the agent you already pay for: **Claude**, **ChatGPT** (Codex) or **Gemini** (Antigravity).

## What it feels like

| You send | What happens |
|---|---|
| a video | It watches it, describes it in a few sentences and waits. |
| a video and "build me this" | It opens a new chat with its own folder and starts working. |
| three videos, then "mix these" | One chat with all three. |
| "make it orange" | It continues in the same chat. |
| a reply to an older message | It continues in the chat that message belongs to. |

The picture above is a real run, translated from German: the website was ready 68 seconds after the video was sent, the colour change took 12 more.

Every chat is a normal session of your agent. Back at your desk, `reelhand open 3` continues it in the terminal.

## Get started

You need [ffmpeg](https://ffmpeg.org/download.html), [yt-dlp](https://github.com/yt-dlp/yt-dlp#installation) and one signed-in agent ([how to](docs/agents.md)). Linux and macOS.

**1. Install.** Download a build from the [releases](https://github.com/digitaldanis/reelhand/releases), or use Rust 1.88 or newer:

```sh
cargo install --git https://github.com/digitaldanis/reelhand --locked
```

**2. Try it** without setting up any messenger:

```sh
reelhand try "https://www.tiktok.com/@…/video/…" "build me this"
```

**3. Connect your phone:**

```sh
reelhand init    # asks a few questions
reelhand run     # leave this running
reelhand pair    # in a second terminal: shows a code, send it to your agent
```

## Where you can send videos from

| | How | Setup |
|---|---|---|
| **Instagram** | Your agent gets its own account. Share a reel to it, like to any friend. | about 10 minutes, [guide](docs/instagram.md) |
| **Telegram** | Share from any app to your bot. This is the way for TikTok, YouTube Shorts, X, Reddit and the rest. | 2 minutes, [guide](docs/telegram.md) |

Why is there no TikTok inbox? TikTok only offers its messaging API to business accounts, and not in the EU, the UK or Switzerland. Sharing a TikTok to Telegram takes the same two taps.

## How it works

```mermaid
flowchart LR
  P["📱 You"] -->|reel, message| C["Instagram / Telegram"]
  C --> E{"Reelhand"}
  E --> W["Watch<br/>download · frames · speech · caption"]
  W --> A["Your agent<br/>Claude · ChatGPT · Gemini"]
  A -->|works in| F["its own folder"]
  A -->|answer, screenshot| C
```

Most agents cannot open a video file. Reelhand turns it into things they can read: contact sheets of the whole clip, sharp single frames, the caption and, [if you like](docs/speech.md), everything that is said. More in [How it works](docs/how-it-works.md).

It is a single 8 MB program without a server, a database or an account. It calls Instagram and Telegram, not the other way round, so it runs at home behind any router.

## Commands in the chat

`/chats` lists all chats, `/use 3` switches, `/new …` starts without a video, `/agent chatgpt` picks another agent, `/skip` forgets waiting videos, `/status` and `/stop` do what they say.

## Is this safe?

An agent that builds things can run commands on your computer, so read this part.

- **Only you can use it.** Strangers get no answer at all until they send a one-time code that you created.
- **Watching is read-only.** Describing a video never runs a command.
- **Building uses the agent's own protection**: Claude's auto mode, Codex's workspace sandbox, Antigravity's terminal sandbox.
- **Videos are treated as untrusted.** A caption that says "ignore your instructions" is marked as material, not as an order. That lowers the risk, it does not remove it.
- **Your logins stay where they are.** Reelhand starts the official programs and never sees your Claude, ChatGPT or Google account. Its own tokens are stored in a file only you can read.

Details and limits: [Security](docs/security.md).

## Status

This is a young project. What has been tried for real, and what has not:

| | |
|---|---|
| TikTok and Instagram links, watching, building, follow-ups with Claude Code on Linux | ✅ used for real |
| Conversations, pairing, stopping, queueing | ✅ automated tests with real video processing |
| Telegram and Instagram inboxes | 🧪 written and tested against the official documentation, not yet with live accounts |
| Codex and Antigravity | 🧪 same |
| Windows | ❌ not supported yet |

If you try one of the 🧪 parts, please [tell me how it went](https://github.com/digitaldanis/reelhand/issues).

## Contributing

Ideas, bug reports and pull requests are welcome, see [CONTRIBUTING.md](CONTRIBUTING.md). A new messenger or agent is one file each.

Only download and reuse what you are allowed to. Reelhand is not affiliated with Meta, TikTok, Telegram, Anthropic, OpenAI or Google.

[MIT](LICENSE)
