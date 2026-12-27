---
'@rsvelte/cli': minor
---

On macOS and Linux, the `rsvelte` command starts without Node after its first run in a project, about 50 ms sooner. The first run changes the command in `node_modules` to start the native program. The package still has no install script, which npm 12 and pnpm block by default. On Windows, with Yarn 2 or later, and where nothing can write to `node_modules`, Node starts the program as before.
