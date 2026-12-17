# Using ZeroClaw from the terminal (Pi Zero 2 W)

ZeroClaw **v0.9.1** is installed for user `aniket` at `~/.cargo/bin/zeroclaw`, along with `zerocode`, a terminal UI. **No AI provider is configured yet**, so that's step 2.

> [!NOTE]
> All AI inference runs at the provider (OpenRouter, Gemini, Anthropic, …) or on another machine running Ollama. The Pi Zero 2 W only has 512 MB of RAM, so it can't run models locally, but it runs the agent itself easily.

## 1. Connect

Use whichever route works:

```powershell
ssh aniket@RP            # home Wi-Fi
ssh aniket@10.55.0.1     # USB cable
ssh aniket@192.168.4.1   # after joining the RP-Zero-AP hotspot
```

On the Pi, load the PATH once per session if `zeroclaw` isn't found:

```bash
source ~/.bashrc
zeroclaw --version        # zeroclaw 0.9.1
```

## 2. Pick a provider and get an API key

| Provider id | Good for | Where to get a key |
|---|---|---|
| `openrouter` | One key, hundreds of models (several free ones) | openrouter.ai → Keys |
| `gemini` | Generous free tier | aistudio.google.com → API key |
| `anthropic` | Claude models | console.anthropic.com |
| `openai` | GPT models | platform.openai.com |
| `ollama` | Free, runs on your **PC**, which must be reachable from the Pi | ollama.com |

Run `zeroclaw providers` to list all 83 supported providers.

## 3. Create your first agent

**Recommended: interactive.** The key is typed into a masked prompt and never lands in your shell history.

```bash
zeroclaw quickstart
```

**Non-interactive.** Put a **space before the command** so bash doesn't save it to history (Pi OS uses `HISTCONTROL=ignoreboth`):

```bash
 zeroclaw quickstart --model-provider openrouter --model <model-id> --api-key <YOUR_KEY> --agent pi
```

Then check it:

```bash
zeroclaw agents list      # should show: pi
zeroclaw status           # ModelProvider / Agents should now be filled in
zeroclaw doctor           # diagnostics
```

## 4. Chat

```bash
zeroclaw agent -a pi                                   # interactive chat (Ctrl+C / Ctrl+D to quit)
zeroclaw agent -a pi -m "What's the CPU temperature?"   # one-shot question
zerocode                                               # full-screen terminal UI
```

Useful flags: `--model <id>` (override the model), `-t 0.2` (temperature), `--session-state-file chat.json` (resume a conversation later), `-v` (show logs).

## 5. Test ideas

```bash
zeroclaw agent -a pi -m "Show disk usage and the 5 largest folders in my home directory"
zeroclaw agent -a pi -m "Check if any systemd services have failed and explain why"
zeroclaw agent -a pi -m "Explain the output of: vcgencmd get_throttled"
zeroclaw agent -a pi -m "Write a bash script that logs CPU temp every minute to ~/temp.log"
```

Check what the agent may do on your Pi before giving it bigger tasks:

```bash
zeroclaw security          # active security posture (what tools/commands are allowed)
```

## 6. Run it always-on (optional)

Lingering is already enabled, so the service keeps running after you log out and after reboots.

```bash
zeroclaw service install
zeroclaw service start
zeroclaw service status
zeroclaw service logs      # live logs (Ctrl+C to exit)
```

The daemon also starts the **web dashboard / gateway**, listening on the Pi at `127.0.0.1:42617` (localhost only, so it isn't exposed on your network). To open it from your PC, tunnel it through SSH:

```powershell
ssh -L 42617:127.0.0.1:42617 aniket@RP
# keep that window open, then browse to http://localhost:42617
```

On the Pi, show the pairing code with: `zeroclaw gateway get-paircode`

## 7. Settings & housekeeping

```bash
zeroclaw config list                      # all 700+ settings
zeroclaw config list --filter gateway     # filter by prefix
zeroclaw config get gateway.port
zeroclaw config set <path> <value>        # secrets prompt with masked input if value omitted
zeroclaw models list                      # cached models for the provider
zeroclaw cron --help                      # scheduled tasks
zeroclaw skills --help                    # custom capabilities
zeroclaw memory --help                    # agent memory
zeroclaw update                           # update ZeroClaw
```

Default spend limits are **\$10/day and \$100/month** (shown in `zeroclaw status`). Config lives in `~/.zeroclaw/config.toml`.

## Troubleshooting

| Symptom | Fix |
|---|---|
| `zeroclaw: command not found` | `source ~/.bashrc`, or use `~/.cargo/bin/zeroclaw` |
| `--agent <AGENT>` required | Run `zeroclaw quickstart` first, then use `-a <alias>` |
| Auth / 401 errors | Re-enter the key: `zeroclaw config set` on the provider's key path (see `zeroclaw config list --secrets`) |
| Slow first reply | Normal on a Zero 2 W: it's network-bound. Try a faster model or provider. |
| Service won't stay up | `zeroclaw service logs` and `zeroclaw doctor` |
