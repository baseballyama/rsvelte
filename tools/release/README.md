# Release

A release publishes the `rsvelte` command (`@rsvelte/cli`), rsvelte's JavaScript API
(`@rsvelte/rsvelte`) and `@rsvelte/eslint-plugin` to npm, and the programs to a GitHub release.
[Changesets](https://github.com/changesets/changesets) decides the version: a pull request that
changes what a user sees adds `.changeset/<name>.md`, which names the bump and the changelog
line:

```md
---
'@rsvelte/cli': patch
---

`rsvelte format` keeps a blank line after a comment.
```

[The changeset check](../../.github/workflows/changeset.yml) fails a pull request that changes
the sources of a release, such as `crates/**/src`, but adds no changeset. For a change that users
cannot notice, add an empty one with `pnpm changeset --empty`, or the label `skip-changeset`.

On each push to `main`, [the release workflow](../../.github/workflows/release.yml) opens or
updates the pull request "Release `@rsvelte/cli`". It runs `pnpm run release:version`: Changesets
writes the version and the changelog into [`apps/cli`](../../apps/cli),
[`apps/rsvelte`](../../apps/rsvelte) and the Visual Studio Code extension,
[`apps/vscode`](../../apps/vscode), and `node tools/release/release.ts version` copies the
version into `Cargo.toml` and `Cargo.lock`. The three are a `fixed` group in
[`.changeset/config.json`](../../.changeset/config.json), so a release gives them one version: the
one `rsvelte --version` reports, from `Cargo.toml`.
Merging that pull request releases the version, because its tag `v<version>` does not exist
yet.

The workspace and the site run the published `@rsvelte/cli`, pinned to an exact version. Changesets
leaves that pin alone (`bumpVersionsWithWorkspaceProtocolOnly` in
[`.changeset/config.json`](../../.changeset/config.json)): the version it writes is not on npm
yet, so neither `pnpm-lock.yaml` nor a frozen install could resolve it. The site compiles with that
release, so its `svelte` is the version the release reproduces, and the two pins move together.

Once npm has the version, the release starts [Update the site](../../.github/workflows/update-site.yml).
It moves the pins in a pull request, and merges it when CI and the changeset check pass. When one of
them fails, the pull request stays open for a person to fix and merge. To retry, delete its branch
and run the workflow by hand with the version. The workflow opens and merges the pull request as a
GitHub App, because GitHub starts no workflow for what the workflow's own token pushes. It needs:

1. A GitHub App with the repository permissions "Contents: Read and write" and "Pull requests: Read
   and write", installed on this repository only.
2. The repository variable `UPDATE_APP_CLIENT_ID`, with the App's client ID. Without it, a release
   skips the update.
3. The repository secret `UPDATE_APP_PRIVATE_KEY`, with a private key of the App.

Each platform builds `rsvelte`, `rsvelte-content-mapper` and the Node addon
(`crates/hosts/node`), and one job builds the WebAssembly module. Then
`node tools/release/release.ts stage` writes the packages:

- `@rsvelte/eslint-plugin`, from [`apps/rsvelte/eslint-plugin`](../../apps/rsvelte/eslint-plugin),
  which turns off the ESLint rules `rsvelte lint` runs.
- `@rsvelte/cli-<platform>` for each platform in `stage.ts`, with its two programs.
- `@rsvelte/cli`, which depends on every platform package. npm installs only the one for the
  machine. The package's `rsvelte` command is [`apps/cli/launcher.js`](../../apps/cli/launcher.js),
  which starts that program with Node. On macOS and Linux, its first run in a project makes the
  command start the program itself ([`apps/cli/replace.js`](../../apps/cli/replace.js)). Its README is [`apps/cli/README.md`](../../apps/cli/README.md).
- `@rsvelte/rsvelte-<platform>` for each platform, with the addon `rsvelte.node` and the
  content mapper it starts.
- `@rsvelte/rsvelte`, from [`apps/rsvelte`](../../apps/rsvelte), with the WebAssembly module. It
  depends on every addon package, and
  [`apps/rsvelte/binding.js`](../../apps/rsvelte/binding.js) finds the machine's in its
  `platforms.json`, as the command of `@rsvelte/cli` does.

The workflow publishes in that order, so that each platform package is on npm before the
package that depends on it. Last comes the GitHub release with each platform's programs, which
makes the tag. It skips what an earlier attempt already published, so the next push to `main`
finishes a partial release. Run it by hand (`workflow_dispatch`) to build and stage without
publishing.

npm refuses the name `rsvelte` as too close to `svelte`, so the command package has a scope.

npm trusted publishing cannot create a package. Before the first release, publish each
package once by hand. Then add this repository's release workflow as its trusted publisher on
npmjs.com, and check "Allow npm publish". Without it npm accepts only `npm stage publish`, and
the workflow's `npm publish` fails with 403.

## Profile-guided optimization

Each platform builds its programs and its addon in two jobs, with `node tools/release/pgo.ts
<programs|addon> --target <triple>`. The script first builds an instrumented version. That runs
`rsvelte format` twice (default and other options) and `rsvelte lint` over the corpus sources in
[`pgo-training.json`](pgo-training.json), and `rsvelte typecheck` over a generated project. The
addon also compiles and parses the components of those sources (`compile-training.ts`). Last, the
script merges the profiles and builds again with them. Measure speed on the sources that list
leaves out. On x86_64 macOS the training runs under Rosetta.

The addon's job also builds the content mapper, which `rsvelte typecheck` starts from the addon's
directory. The release ships the one from the programs' job.

The second build uses the profile only where it compiles a function exactly as the first did, so
the two builds differ in `RUSTFLAGS` alone (`pgo.test.ts`). The script fails when format, lint
and typecheck counted almost nothing, or when no component compiles or parses. It also fails when
the second build finds no profile for more than 10,000 functions, which a change to one build's
cargo settings causes.
