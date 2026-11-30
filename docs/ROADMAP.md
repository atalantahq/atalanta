# Roadmap

What's planned for the next releases. [STATUS.md](STATUS.md) says what has been verified so far; this page says what's next. Plans change; the [changelog](../CHANGELOG.md) is the record of what shipped.

## 0.3.0: Firefox

- **Firefox** over WebDriver BiDi (`web.browser: firefox`), through the `BrowserProtocol` seam the Chrome driver already uses. Headless on macOS and Linux, and tested in CI on both.
- Not on Firefox yet: request mocks and `block`, the network wait, cross-origin frames, file inputs, device profiles, `--parallel` and video. A suite that asks for one fails as a config error that names the browser; it is never skipped.
- iOS: real iPhones reconnect after the usbmux connection drops, and permission prompts in other languages are answered.
- Android: the demo-mode state is reset before and after each test.

## Later

- **Firefox parity** with Chrome: the options above.
- **Safari** over `safaridriver`, macOS only and not headless, and `--browser` on `atalanta run` so one suite can run on each engine in a CI matrix. Real mobile Safari on an iOS simulator after that.
- AtalantaRunner, Wi-Fi iPhones and crash detection on real iPhones.
- Device clouds.
- The GitHub Action and the opt-in device workflows run on GitHub.
- API tests over TLS against a real server; AI providers other than Anthropic against their real APIs.
