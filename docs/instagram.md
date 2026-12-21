# Instagram

Your agent gets its own Instagram account, and you DM reels to it. Reelhand uses Meta's official API, so there is no password sharing and no fake browser that could get an account banned.

You have to create the account yourself. Instagram does not allow programs to do that.

## 1. Create the account

1. In the Instagram app, add a new account for your agent.
2. Switch it to a professional account: **Settings → Account type and tools → Switch to professional account**. It is free, any category works.
3. Keep it **public**, Meta requires that. Only people you connect can use the agent anyway.

## 2. Create a Meta app

This is what gives you a token. Nobody else will ever see this app.

1. Open [developers.facebook.com/apps](https://developers.facebook.com/apps) and click **Create App**.
2. Use case **Other**, type **Business**, any name.
3. Find **Instagram** in the product list and click **Set up**. You land on **API setup with Instagram login**.
4. Under **Generate access tokens**, add your agent's account and log in with it. Allow access to messages.
5. Click **Generate token** and copy it.

You do not need App Review: Meta's Standard Access covers accounts you own and have added to your app.

Meta moves these buttons around from time to time. Their [current guide](https://developers.facebook.com/documentation/instagram-platform/create-an-instagram-app) has the exact names.

## 3. Connect

```sh
reelhand init    # answer "y" at Instagram and paste the token
reelhand run
reelhand pair    # second terminal
```

Send the code from your own account to the agent's account. When it answers, share a reel to it.

## If nothing arrives

- In the agent's account, look for **Settings → Messages and story replies → Message controls → Connected tools** and allow access to messages.
- Look into the message requests of the agent's account and accept the conversation once.
- `reelhand doctor` checks the token. `REELHAND_LOG=reelhand=debug reelhand run` shows more.
- Some reels are not passed on by Instagram, for example from private accounts. Then send the link instead.

## Good to know

- Tokens expire after 60 days. Reelhand renews yours every week while it is running.
- Instagram allows answers for 24 hours after your last message. If a chat takes longer, write again.
- The API cannot send files from your computer. You get the path instead. Telegram can send them.
- One message holds 1000 bytes, so longer answers arrive in parts.

## Webhooks instead of polling

By default Reelhand asks for new messages every 6 seconds. If you have a public HTTPS address, Instagram can call you instead:

```toml
[instagram]
enabled = true
mode = "webhook"
webhook_bind = "127.0.0.1:8788"
```

Add `instagram_app_secret` and a random `instagram_verify_token` to `secrets.toml`, point your reverse proxy to that address, and enter `https://your.domain/instagram` with the same verify token in the Meta app under **Configure webhooks**. Subscribe to `messages`. Requests without a valid signature are refused.
