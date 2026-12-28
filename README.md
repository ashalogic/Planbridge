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

PlanBridge runs in your menu bar or system tray. Sign in with ChatGPT once, then use an eligible plan in local apps that support a custom OpenAI base URL. PlanBridge forwards requests to OpenAI using the Responses API or basic Chat Completions.

[Website](https://ashalogic.github.io/Planbridge/) · [Usage](#usage) · [n8n](#use-with-n8n) · [Report an issue](https://github.com/ashalogic/Planbridge/issues/new) · [MIT License](LICENSE)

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

Keep your local key private. Any app with access to it can use your plan while the gateway is running.

### Use with n8n

<p align="center"><img src="docs/assets/workflow.svg" width="248" alt="A local key connects a workflow trigger to a model response"></p>

1. In local n8n, create an **OpenAI** credential. Paste PlanBridge’s **Local API key** into **API Key** and set **Base URL** to `http://127.0.0.1:8787/v1`.
2. Add the official [OpenAI node](https://docs.n8n.io/integrations/builtin/app-nodes/n8n-nodes-langchain.openai/text-operations/), choose **Generate a Model Response**, select your credential and a listed model, and turn **Store** off.
3. Try a prompt like “Summarize these meeting notes in three bullets” and pass in the notes from the previous node.

Run n8n directly on the same computer. In n8n Cloud or an isolated Docker container, `127.0.0.1` points to the worker itself.

Local Node-RED flows and Python or Node.js scripts can use the same URL and key.

## Development

```sh
npm test
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm run build
```

PlanBridge is an independent open-source preview.
