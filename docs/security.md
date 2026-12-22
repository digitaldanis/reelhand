# Security

Reelhand connects a messenger to a program that can change files and run commands on your computer. Here is what protects you, and where that ends.

## Who can talk to it

- Nobody, until you run `reelhand pair` and somebody sends that code. It works once, for 15 minutes, and is thrown away after 10 wrong guesses.
- Strangers get no answer, and their videos are not downloaded.
- Connected people cannot see each other's chats, but their agents run under the same user account on your computer. Only connect people you would let sit at your keyboard.
- Whoever takes over your Instagram or Telegram account can use your agent. Turn on two-factor authentication. `reelhand people --remove telegram:12345` disconnects an account.

## What a video can do

A video, its caption or its sound may contain instructions meant for your agent (prompt injection).

- Describing a video is read-only with the built-in agents. Custom agents have to take care of that themselves.
- Agents are told that all of this is material from strangers, and captions are quoted.
- While building, the agent's own sandbox or permission system applies.

None of this is a guarantee. For more distance, run Reelhand in a virtual machine or under a separate user.

Downloads are limited in size, length and time, and only links to known video sites are opened as videos. ffmpeg may only open the downloaded file, and playlist formats are refused, so a crafted file cannot pull in others.

## Tokens

- `secrets.toml` is readable only by you (mode 0600; on Windows it is in your user profile). Settings are kept in a separate file, so you can share those.
- Tokens are not written to logs or error messages and are not passed to agents through the environment.
- An agent runs as your user. With `access = "full"`, or if it leaves its sandbox, it could read that file. Environment variables (`REELHAND_TELEGRAM_TOKEN`, …) keep tokens off the disk.
- Reelhand never sees the login of your Claude, ChatGPT or Google account.

## Where your data goes

Messages go through Meta or Telegram. Pictures, captions and your messages go to your agent's provider. With `transcribe.mode = "api"`, the sound goes to that API. There is no telemetry and no Reelhand server.

## Reporting a problem

Please use [private vulnerability reporting](https://github.com/digitaldanis/reelhand/security/advisories/new) instead of a public issue.
