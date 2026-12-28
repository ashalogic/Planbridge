# PlanBridge

![A teal and white bridge between a local access key and an app window](docs/assets/planbridge.svg)

PlanBridge is a desktop tray app that connects compatible local tools to an eligible ChatGPT plan. Sign in with ChatGPT, approve plan usage, then point your tool at `http://127.0.0.1:8787/v1` and use the local key shown in PlanBridge.

This preview supports the Responses API and basic Chat Completions. Keep the gateway on your own machine and the local key private.

To run from source, install the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), then run `npm ci` and `npm run dev`.

[Project page](docs/index.html) · [MIT License](LICENSE)
