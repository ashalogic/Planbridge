# PlanBridge

A tiny Tauri v2 menu-bar / tray utility that connects an eligible ChatGPT plan to local, compatible applications using the official Sign in with ChatGPT (SIWC) open-source integration. The app is a preview implementation, not a fully tested release.

## What it does

- A fixed 340 × 384 white panel; vanilla HTML, CSS and JavaScript. No frontend framework, runtime npm dependencies, web server, Docker, or Codex CLI.
- Browser-based SIWC with a loopback callback, PKCE, state and nonce; verified ID token and a stable app host ID.
- Provider credentials encrypted using XChaCha20-Poly1305; vault master key in the operating system credential store. Credentials never appear in the webview or logs. Linux requires a working Secret Service provider.
- Local bearer key is distinct from the provider token. Start/stop gateway, regenerate/copy local key, and sign out; sign-out tries provider revocation and clears local provider secrets.
- Model discovery, native Responses streaming / collected responses, and a limited Chat Completions adapter. Function schemas are grouped for the SIWC preview contract; tools are executed externally, not by PlanBridge.
- GitHub Actions matrix builds macOS Apple Silicon and Intel, Windows x64, Linux x64 and ARM64. Tag releases are draft prereleases for review.

## Development

Install prerequisites from [Tauri v2](https://v2.tauri.app/start/prerequisites/). On Mac, install the Xcode command line tools if necessary (`xcode-select --install`). Install stable Rust, Node.js LTS and npm.

```sh
npm install
npm test
npm run dev
```

Open the tray panel and choose **Continue with ChatGPT**. Review and approve the separate plan-use permission in your system browser. Only eligible authorized accounts may perform inference. After successful authorization the gateway starts at:

```
http://127.0.0.1:8787/v1
```

Copy the displayed local bearer key (not an OpenAI API key) into a client's credential. To verify health:

```sh
curl -fsS http://127.0.0.1:8787/health
```

Use a client configured for Responses API if available, discover models through GET /v1/models, select a listed slug, and omit stateful response IDs and unsupported parameters. For security, the listener is loopback-only and no broad CORS policy is enabled. Docker's host reachability varies by OS and Docker backend; host.docker.internal access must be verified separately. No LAN binding is implemented in this preview.

## Tests and releases

```sh
npm test
cargo test --manifest-path src-tauri/Cargo.toml
npm run build
```

Create a new empty public GitHub repository under your own account, then from this folder:

```sh
git init -b main
git add .
git commit -m "Initial PlanBridge preview"
gh auth login
gh repo create planbridge --public --source=. --remote=origin --push
git tag v0.1.0
git push origin v0.1.0
```

The version in package.json, Cargo.toml, and tauri.conf.json should be updated together before tagging. Review draft GitHub Releases before publishing. Unsigned preview artifacts may trigger OS warnings; macOS notarization and Windows signing require your own credentials and certificates, which are not included. Do not bypass OS security warnings for unverified binaries.

## Limitations / review before release

The official plan-usage API is in preview. We send store=false, stream=true upstream, process completion for buffered requests, and reject unsupported parameters rather than pretending to implement them. Chat Completions translation covers basic text, image inputs and function-call mapping; named tool choice and other chat-only fields are intentionally rejected. Native tool compatibility, SSE with live upstream, model availability, n8n integration, callback behavior, clipboard, and platform-specific tray/packaging still require testing. Native Responses passthrough requires clients to handle stream failure and completion correctly. No arbitrary remote routing, automatic paid fallback, or use of private backend endpoints. An identity-only sign-in does not grant model access. The current UI supports one selected registration; switching between accounts/workspaces needs a future account picker. The gateway must not be exposed publicly; any client possessing the local key can consume the connected account's eligible usage.

In the authoring workspace the JS and asset checks passed. Rust and native WebView runtime binaries were unavailable, so no successful native build or OAuth login has been verified. GitHub publication also requires authenticated access to the user's repository.

## Official documentation

- [Sign in with ChatGPT OSS overview](https://developers.openai.com/siwc/token-sharing-open-source)
- [Registration and sign-in](https://developers.openai.com/siwc/token-sharing-open-source/sign-in)
- [Models and inference](https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference)
- [Preview limitations](https://developers.openai.com/siwc/token-sharing-open-source/preview-limitations)
- [Tauri project setup](https://v2.tauri.app/start/create-project/)
- [Tauri GitHub build pipeline](https://v2.tauri.app/distribute/pipelines/github/)

PlanBridge is an independent open-source project, not an OpenAI product. The use of ChatGPT sign-in is subject to account eligibility and applicable terms. The illustration and bridge mark are original product assets, inspired by a small teal-on-white spot-illustration treatment.
