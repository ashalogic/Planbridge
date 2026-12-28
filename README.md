<h1 align="center">PlanBridge</h1>

<p align="center">
  <img src="docs/assets/planbridge.svg" width="300" alt="White and teal bridge with an access key and a terminal window">
</p>

<p align="center">
  <a href="https://github.com/ashalogic/Planbridge/actions/workflows/release.yml"><img src="https://github.com/ashalogic/Planbridge/actions/workflows/release.yml/badge.svg" alt="Build and release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT License"></a>
</p>

PlanBridge lets you use an eligible ChatGPT plan in **self-hosted n8n workflows**, desktop apps, and scripts. It runs in your menu bar or system tray and gives local tools an OpenAI-compatible base URL and API key.

The gateway listens only on your computer. It sends prompts and workflow data to OpenAI for processing, so you need an internet connection.

[Quick start](#quick-start) · [Use with n8n](#use-with-n8n) · [API](#api) · [Troubleshooting](#troubleshooting) · [Website](https://ashalogic.github.io/Planbridge/)

## Quick start

1. Install a build from [GitHub Releases](https://github.com/ashalogic/Planbridge/releases) if available for your platform, or [run from source](#run-from-source).
2. Open PlanBridge from the menu bar or system tray. Select **Continue with ChatGPT** and approve access in your browser.
3. When you see **Gateway ready**, copy the **Base URL** and **Local API key**. Keep PlanBridge running while your tools use it.

Anyone with the key and access to the gateway can use your plan. Save the key in your tool’s credential manager. If it leaks, select **Regenerate key** in PlanBridge and update each connected tool.

## Use with n8n

This example turns meeting notes into a list of action items using the official [OpenAI node](https://docs.n8n.io/integrations/builtin/app-nodes/n8n-nodes-langchain.openai/text-operations/). You can test it with sample text before connecting a real data source.

**Run n8n directly on the same computer as PlanBridge.** In n8n Cloud, a remote worker, or an isolated Docker container, `127.0.0.1` points to the environment running the workflow. It cannot reach PlanBridge at the address below.

### 1. Create an OpenAI credential

In n8n, create a new **OpenAI** credential named `PlanBridge` so you can easily identify it in workflows.

| Credential field | Value |
| --- | --- |
| Base URL | `http://127.0.0.1:8787/v1` |
| API Key | Paste the **Local API key** from PlanBridge |
| Organization ID | Leave blank |

Save the credential. Use the base URL exactly as shown. The node appends the endpoint path.

### 2. Build a test workflow

Connect **Manual Trigger → Edit Fields (Set) → OpenAI**.

In **Edit Fields**, add a string field named `notes` and paste this sample value.

> Maya will send the revised proposal by Friday. Sam will book the demo room. The team agreed to keep the current pricing.

In **OpenAI**, configure the following fields.

| Setting | Value |
| --- | --- |
| Credential | `PlanBridge` |
| Resource | **Text** |
| Operation | **Generate a Model Response** |
| Model | Choose a model from the list |
| Messages | Add a **Text** message with the **User** role |
| Options → Store | **Off** |

**Turn Store off explicitly.** n8n defaults to storing responses, and PlanBridge rejects requests with `store: true`. Leave other optional settings unset for the first run.

Switch the message prompt to **Expression** and enter this text.

```text
Extract the action items from these meeting notes.
Use one bullet per task. Include the owner and deadline.
If a deadline is missing, write "unspecified". Skip decisions without a task.

{{ $json.notes }}
```

### 3. Check the result

Select **Execute workflow** and inspect the OpenAI node’s output. Expect two tasks, with wording similar to the following.

- Maya — Send the revised proposal — Friday
- Sam — Book the demo room — unspecified

To use real notes, replace the sample value in **Edit Fields** with a field from an earlier node. Keep the output field named `notes` so the prompt continues to work.

## API

For other clients, use the same base URL and send the local key as `Authorization: Bearer <local-key>`.

| Endpoint | Purpose |
| --- | --- |
| `GET /v1/models` | List models visible to your account |
| `POST /v1/responses` | Generate a response from text or an array of messages |
| `POST /v1/chat/completions` | Support basic Chat Completions clients |

To test the connection independently of n8n, set `PLANBRIDGE_API_KEY` in your shell to the local key and run the following command.

```sh
curl -sS http://127.0.0.1:8787/v1/models \
  -H "Authorization: Bearer $PLANBRIDGE_API_KEY"
```

A successful response contains a `data` array of models. Use a returned `id` as the model name in your client.

PlanBridge supports a subset of the OpenAI API. For Responses requests, omit `store` or set it to `false`. Parameters such as `temperature`, `max_output_tokens`, and `previous_response_id` are unsupported. Include any context the model needs in the current request.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| Connection refused | Confirm PlanBridge shows **Gateway ready** and the n8n worker runs directly on the same computer. |
| Port 8787 is unavailable | Check for another PlanBridge instance or a service already using that port. |
| Credential test fails | Verify the URL ends in `/v1` and copy the current local key again, especially after regenerating it. |
| `ChatGPT plan usage requires store=false` | In the OpenAI node, add **Store** under **Options** and turn it off. |
| `Unsupported ChatGPT plan parameter` | Remove the named option from the request. Setting it to zero or false may still send it. |

If the problem persists, [open an issue](https://github.com/ashalogic/Planbridge/issues/new) with your OS, PlanBridge version, n8n version, and redacted error message. Remove keys and private workflow data before sharing.

## Run from source

Install Node.js 22, stable Rust, and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform. From the repository root, run the following commands.

```sh
npm ci
npm run dev
```

### Test and build

```sh
npm test
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm run build
```

PlanBridge is an independent open-source preview released under the [MIT License](LICENSE).
