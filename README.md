<p align="center">
  <img src=".github/gryt-logo.svg" width="96" alt="Gryt's owl logo in orange">
</p>

<h1 align="center">Gryt's fork of GPUI</h1>

<p align="center">
  <a href="https://github.com/zed-industries/zed/tree/main/crates/gpui">GPUI</a>, the UI framework from <a href="https://zed.dev">Zed</a>, with the changes <a href="https://github.com/Gryt-chat/grytrs">GrytRS</a> needs.<br>
  It's a fork, not a Zed project. Zed Industries doesn't maintain it or vouch for it.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/based%20on-Zed%20b5cd310-blue" alt="Based on Zed b5cd310">
  <img src="https://img.shields.io/badge/gpui-Apache--2.0-orange" alt="GPUI is Apache-2.0">
</p>

> [!CAUTION]
> AI wrote these changes, like the rest of GrytRS, and nobody has read them line by line. Use them at your own risk.

## What's here

The whole Zed tree at [`b5cd310`](https://github.com/zed-industries/zed/commit/b5cd310), so the GPUI crates build the way they do upstream. GrytRS only uses `gpui` and its platform crates (`gpui_platform`, `gpui_macos`, `gpui_windows`), and that's where all the changes are.

## What we added

| Area | Change |
|---|---|
| Video under the UI | Underlays on macOS and Windows: a native layer under GPUI's, seen through a hole with rounded corners |
| Screen sharing | `shareable()` and `capture()` on the macOS screen capture |
| Blur | A backdrop blur, drawn on Metal and DirectX |
| Emoji | Apple Color Emoji at Chromium's size, and COLRv1 emoji through Direct2D on Windows |
| Text | Font size and letter spacing per text run, and a space at the end of a wrapped line hangs past the edge as in CSS |
| Images | A picture drawn at under half its size is drawn from a copy halved with a filter, so it doesn't alias |
| Zoom | Page zoom for the whole window, and `Window::with_element_scale` |
| Testing | `Window::render_to_image`, and `Window::capture_layout` to read a frame like the DOM |
| Lists | `ListState::top_when_short`, so a bottom-aligned list that its items don't fill starts them at the top |
| Accessibility | Nodes are named by their text, and mouse-down handlers offer Click |
| Linux | Hiding a window, and raising it with an activation token |

Most came in as their own PR, so `git log` shows each change and why.

## Using it

Pin a commit, like GrytRS does:

```toml
gpui = { git = "https://github.com/Gryt-chat/zed-gpui", rev = "<commit>" }
```

## License

GPUI is Apache-2.0 ([LICENSE-APACHE](LICENSE-APACHE)), and every file we changed is marked as changed, as Apache-2.0 asks. The rest of the Zed tree keeps Zed's licenses.

Backdrop glass is ported from glass-effect-webgpu, which is MIT. Its notice is in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Zed and the Zed logo belong to Zed Industries. This fork isn't affiliated with them.
