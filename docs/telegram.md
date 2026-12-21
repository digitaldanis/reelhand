# Telegram

The quickest way to start, and the way to go for TikTok, YouTube Shorts, X and everything else with a share button.

1. Open [@BotFather](https://t.me/BotFather), send `/newbot` and pick a name. You get a token.
2. Run `reelhand init`, answer "y" at Telegram and paste the token.
3. Start `reelhand run`, then `reelhand pair` in a second terminal.
4. Send the code to your bot.

Now tap **Share → Telegram → your bot** in any app. Add a message right away or send it afterwards.

## Good to know

- Videos you upload directly may be up to 20 MB. That is a limit of Telegram's bot API. Links do not have it.
- Bots are not end-to-end encrypted, Telegram can read these chats.
- Reelhand ignores groups, otherwise everybody in there could use your agent.
- Files that your agent puts into `outbox/` arrive in the chat, up to 45 MB each.
- If your token ever leaks, send `/revoke` to @BotFather.
