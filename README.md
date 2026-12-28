# PlanBridge

Use an eligible ChatGPT plan with compatible tools on your computer. PlanBridge is a Tauri tray app that signs you in with ChatGPT and gives your tools a local API endpoint and access key.

![White and teal bridge with an access key and a terminal window](docs/assets/planbridge.svg)

[Project page source](docs/index.html) · [MIT License](LICENSE)

## Run from source

Install the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), then run these commands from the repository root.

```sh
npm ci
npm run dev
```

## Connect a tool

1. Open PlanBridge from your menu bar or system tray.
2. Select **Continue with ChatGPT** and approve plan usage in your browser.
3. In a compatible tool on the same computer, set the API base URL to `http://127.0.0.1:8787/v1` and paste the local key from PlanBridge into the tool’s API key field.

The preview supports model discovery, the Responses API, and basic Chat Completions. Use a model returned by `GET /v1/models`. Requests are subject to your ChatGPT plan’s eligibility and usage limits. Keep the local key private and the gateway on your computer.

## Development

```sh
npm test
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm run build
```

PlanBridge is an independent open-source preview.
