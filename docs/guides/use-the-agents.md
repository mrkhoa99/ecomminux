# Use the agents

Two agents are in the folder `agents`: one answers staff about their orders, and one helps shoppers to buy. The shop works without them.

**1. Give the server access to Claude**, on the server only: sign in with `ant auth login`, or set `ANTHROPIC_API_KEY`. Each question costs money.

**2. Start it** beside the shop:

```bash
cd agents && npm install && SHOP_ADDRESS=http://127.0.0.1:4000 npm start
```

**3. Add the page for staff** to the admin: build it with `ADMIN_MODULES=assistant npm run build`. The proxy must pass `/agent/` on to port 4200.

**4. Try the storefront**: `cd storefront && npm install && npm run dev`, then open http://127.0.0.1:4300.

**5. Add a microphone**, if you want: `cd agents && npm run voice`, and start the server again. It gets TinyASR and its English model (36 MB) from GitHub.

| Setting | What it does |
|---|---|
| `AGENT_MODEL` | Another model than `claude-haiku-5-5` |
| `AGENT_QUESTIONS_PER_HOUR` | The most questions of all people together, 300 without it |
| `AGENT_PORT` | Another port than 4200 |
| `AGENT_SCRIPT=1` | Prepared sentences without a model, for a preview. The pages say so |

## What the agents can and cannot do

- **The agent of staff only reads**, with the permissions of the person who asks. The amounts in its reports come straight from the shop.
- **The agent of shoppers never orders.** It prepares the order, and a click of the shopper places it.
- Names, email addresses and streets from the form go to the shop, and not to the model. What somebody writes into the chat does go to the model.
- **Speech becomes text in the browser**, with [TinyASR](https://github.com/dkaraush/tinyasr) (Apache-2.0). The sound does not leave the computer of the person. The agent gets the text, as if somebody had typed it, and a word can be heard wrongly. The first time, the browser loads 36 MB. Browsers give a microphone only to pages with https, or on the same computer.
- Before you open the chat to the internet, set a limit for each sender in the proxy, and a spend limit in the Claude Console.
