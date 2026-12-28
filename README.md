<h1 align="center">PlanBridge</h1>

<p align="center"><strong>A local ChatGPT plan gateway for your desktop tools</strong></p>

<p align="center">
  <img src="docs/assets/planbridge.svg" width="300" alt="White and teal bridge with an access key and a terminal window">
</p>

<p align="center">
  <a href="https://github.com/ashalogic/Planbridge/actions/workflows/release.yml"><img src="https://github.com/ashalogic/Planbridge/actions/workflows/release.yml/badge.svg" alt="Build and release"></a>
  <a href="https://github.com/ashalogic/Planbridge/stargazers"><img src="https://img.shields.io/github/stars/ashalogic/Planbridge?style=flat" alt="GitHub stars"></a>
  <a href="https://github.com/ashalogic/Planbridge/forks"><img src="https://img.shields.io/github/forks/ashalogic/Planbridge?style=flat" alt="GitHub forks"></a>
  <a href="https://github.com/ashalogic/Planbridge/issues"><img src="https://img.shields.io/github/issues/ashalogic/Planbridge" alt="Open issues"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT License"></a>
  <a href="https://v2.tauri.app/"><img src="https://img.shields.io/badge/Tauri-v2-24C8D8" alt="Tauri v2"></a>
</p>

PlanBridge is an open-source Tauri tray app that connects compatible local tools to an eligible ChatGPT plan. Sign in with ChatGPT to get a loopback API endpoint and local access key for the Responses API and basic Chat Completions.

[Project page source](docs/index.html) · [MIT License](LICENSE)

## Run from source

Install the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), then run these commands from the repository root.

```sh
npm ci
npm run dev
```

## Usage

1. Open PlanBridge from your menu bar or system tray.
2. Select **Continue with ChatGPT** and approve plan usage in your browser.
3. In a compatible tool on the same computer, set the API base URL to `http://127.0.0.1:8787/v1` and paste the local key from PlanBridge into the tool’s API key field.

The preview supports model discovery, the Responses API, and basic Chat Completions. Use a model returned by `GET /v1/models`. Requests are subject to your ChatGPT plan’s eligibility and usage limits. Keep the local key private and the gateway on your computer.

### Example workflow with n8n

Use the HTTP Request node in a self-hosted n8n workflow running on the same machine and able to reach PlanBridge’s loopback listener. For example, summarize text from a previous node before saving it to a file or database.

1. Create a **Header Auth** credential with name `Authorization` and value `Bearer YOUR_PLANBRIDGE_LOCAL_KEY`. Use that credential for both requests.
2. Send `GET http://127.0.0.1:8787/v1/models` and choose a model ID from `data`.
3. Send `POST http://127.0.0.1:8787/v1/responses` with the following JSON body. Replace the model ID and map your workflow’s text into `input`.

```json
{
  "model": "MODEL_ID_FROM_STEP_2",
  "input": "Summarize this sample text in three bullets.",
  "stream": false
}
```

[HTTP Request node documentation](https://docs.n8n.io/integrations/builtin/core-nodes/n8n-nodes-base.httprequest/)

The same HTTP pattern can be used from a local **Node-RED** flow or a **Python** or **Node.js** script. These are HTTP recipes for the preview. Cloud workers and isolated containers have their own loopback interface.

## Development

```sh
npm test
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm run build
```

PlanBridge is an independent open-source preview.
