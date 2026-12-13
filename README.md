# kumishell

A custom shell for Windows 11: top bar, autohiding dock and an interactive desktop, built with Tauri 2, Rust and Preact.

- **Top bar** reserved as a Windows AppBar; the native taskbar is hidden
- **Dock** with pinned and running apps
- **Desktop** with clock, projects, now playing, calendar, Linear issues and system stats
- **Kumidoro**, a pomodoro timer that never shows time left, controllable from Claude Code over MCP (`http://127.0.0.1:7341/mcp`)
- **Modes** (Koodaus / Fokus / Vapaa) on `Ctrl+Shift+Alt+1/2/3`

Settings live in `%APPDATA%\kumishell\settings.json`.

## Development

```powershell
pnpm install
pnpm tauri dev
```

Quit with Ctrl + right-click on the top bar, so the taskbar and reserved screen space are restored.

## License

[PolyForm Strict 1.0.0](LICENSE.md): free for personal, non-commercial use; no modifications or redistribution.
The icons in `public/icons` have their own license.
