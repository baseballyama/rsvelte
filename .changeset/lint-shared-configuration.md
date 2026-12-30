---
'@rsvelte/cli': patch
---

Make `rsvelte lint` faster: files with the same rules, `settings`, `env` and `globals` now share one configuration. Before, each file built its own, with every global of its `env`.
