# Worktimer

A freelancer work timer: add clients, start and stop sessions, and see a session log and all-time totals per client.

## Mac app

Worktimer runs as a standalone Mac app (built with [Tauri](https://tauri.app)), so nothing needs to be hosted.

**Get the app:** open the repository's **Actions** tab, pick the latest successful **Build Mac app** run, and download **Worktimer-mac** at the bottom. Unzip it, open the `.dmg`, and drag Worktimer into Applications. The app works on both Apple Silicon and Intel Macs.

**First launch:** the app isn't notarized by Apple, so macOS blocks it the first time. Try to open it once, then go to **System Settings → Privacy & Security**, scroll down, and click **Open Anyway**.

**Your data** lives in `~/Library/Application Support/com.namelessenterprises.worktimer/worktimer.db`.
To bring over data from a hosted copy, quit the app and replace that file with the server's `worktimer.db` (the format is the same).

### Building locally

Needs [Rust](https://rustup.rs) and Node.js.

```sh
npm run app        # run in development
npm run app:build  # build Worktimer.app and a .dmg into src-tauri/target/release/bundle
```

## Web version

The original server still works: `npm install && npm start`, then open http://localhost:3000.

## Layout

- `public/index.html` is the whole interface, shared by the web and Mac versions.
- `src-tauri/` is the Mac app: `src/lib.rs` holds the data commands that replace `server.js`.
- `server.js` is the web server.
