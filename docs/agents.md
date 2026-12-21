# Agents

Reelhand starts the official command line program of your agent. Install it, sign in once, done. It uses your normal plan and its limits.

| Agent | Program | Sign in |
|---|---|---|
| Claude | [Claude Code](https://code.claude.com/docs) (`claude`) | start `claude` once |
| ChatGPT | [Codex CLI](https://developers.openai.com/codex/cli) (`codex`) | `codex login` |
| Gemini | [Antigravity CLI](https://antigravity.google/docs/cli/headless/) (`agy`) | start `agy` once |

Choose the default with `reelhand init`, or for your next chats with `/agent chatgpt` in the messenger. Running chats stay with their agent.

## What it may do

```toml
[agents.claude]
access = "build"
```

| `access` | Claude | Codex | Antigravity |
|---|---|---|---|
| `read` | only reads files | read-only sandbox | plan mode |
| `build` (default) | auto mode, anything that would ask is denied | workspace sandbox | auto mode with terminal sandbox |
| `full` | no checks | no sandbox | no checks |

`full` lets the agent do everything you can do, without asking. Only use it on a machine you could wipe.

Claude's auto mode is not available on every plan. If Claude complains, use `extra_args = ["--permission-mode", "acceptEdits"]`; it can then edit files but runs fewer commands.

## Your own agent

Anything that reads a prompt from stdin and prints an answer:

```toml
agent = "mine"

[agents.mine]
bin = "my-agent"
args = ["run", "--session", "{session}"]
resume_args = ["run", "--continue", "{session}"]
```

`{session}` is a name that stays the same for a chat, `{workspace}` is its folder, `{model}` the configured model. Custom agents have no guard rails from Reelhand; `access` does not apply to them, and they are also used for watching.
