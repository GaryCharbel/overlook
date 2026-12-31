# Overlook

[![CI](https://github.com/GaryCharbel/overlook/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/GaryCharbel/overlook/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/GaryCharbel/overlook?label=release&color=FFB224)](https://github.com/GaryCharbel/overlook/releases/latest)
[![Windows only](https://img.shields.io/badge/platform-Windows-0E121E)](#build-it)
[![Read-only](https://img.shields.io/badge/repositories-read%20only-34D399)](#what-it-promises)
[![License: MIT](https://img.shields.io/badge/license-MIT-B3BAD0)](LICENSE)

A small Windows dashboard for the state of your Git repositories at a glance. It shows every repository's branch, uncommitted changes and ahead/behind; **what is blocking each open pull request**, in plain words; and for every branch whether it lives **only on this PC**, **only on GitHub** or **on both**, whether it's **merged**, whether it **reached main**, and whether it's **open in another worktree**; and a **commit graph** of every branch and its GitHub copy in coloured lanes, with branch and tag labels. It is not a Git client. You keep committing and pushing with the tools you already use; Overlook only looks.

<p align="center">
  <img src="docs/img/pulls-dark.png" alt="Overlook's Pull requests screen in the dark theme with sample data: open pull requests grouped as Blocked and Not sure yet, each row naming what is in the way, such as failing checks, conflicts with main, changes requested or checks still running" width="100%">
</p>

<p align="center"><b>The Pull requests screen.</b> · Shown with sample data, like every picture here.</p>

<p align="center">
  <img src="docs/img/repos-dark.png" alt="Overlook's Repositories screen in the dark theme with sample data: a table with one line per repository showing branch, local changes, upstream and open pull requests, with a worktree that needs a look on its own line under its repository" width="100%">
</p>

<p align="center">
  <img src="docs/img/branches-dark.png" alt="Overlook's Branches screen in the dark theme with sample data: one line per branch showing whether it is on this PC, on GitHub or both, merged into develop (including a squash merge by pull request), on main, ahead or behind develop, its last commit and when it was updated" width="100%">
</p>

<p align="center">
  <img src="docs/img/graph-dark.png" alt="Overlook's Graph screen in the dark theme with sample data: recent commits of every branch in coloured lanes that fork and merge, each on one line with branch, GitHub and tag labels, the subject, author, day and short commit id" width="100%">
</p>

<p align="center"><a href="https://github.com/GaryCharbel/overlook/releases/latest"><b>⬇ Download for Windows</b></a></p>

## What it does

| | Screen | What it shows |
|:-:|---|---|
| ✅ | **Repositories** | One line per repository under the folders you choose: branch, uncommitted changes, conflicts, stashes, ahead/behind its upstream, open pull requests and failing or running checks. Worktrees fold into their repository; one that needs a look keeps its own line |
| ✅ | **Pull requests** | Every open pull request, grouped as blocked, not sure yet, ready to merge and drafts, with in plain words what is in the way (failing checks, conflicts, reviews, behind its base). Search, a Mine filter, and a click opens it on GitHub |
| ✅ | **Setup** | Whether Git and the GitHub CLI are installed and signed in, with exactly what to do when something is missing, and the folders Overlook looks in |
| ✅ | **Branches** | One line per branch: **this PC**, **GitHub** or **both**; merged into your working branch (squash merges too, through their pull request); reached main; ahead of and behind your working branch; last commit; open in another worktree. Search, filters, sorting, and a **Fetch** button |
| ✅ | **Commit graph** | Every branch and its GitHub copy in coloured lanes (branches from other remotes are drawn without labels), the newest 300 commits first with **Show more** up to 3000, one line per commit with branch, GitHub and tag labels. **Show in graph** on a branch jumps to it |

## Install

Download `Overlook_…_x64-setup.exe` from the [latest release](https://github.com/GaryCharbel/overlook/releases/latest) and run it. It installs for your user only. The installer isn't code-signed yet, so Windows SmartScreen may warn the first time: choose **More info → Run anyway**.

Overlook needs [Git for Windows](https://git-scm.com/) (2.41 or newer for the Branches screen). For pull requests and checks it also uses the [GitHub CLI](https://cli.github.com/), signed in with `gh auth login`; without it, everything on your PC still shows.

## Why

Most Git apps are built for making changes, so the questions you have before changing anything get buried:

- **Where does this branch live?** On this PC, on GitHub, or both, and is either side ahead?
- **Can I delete it?** Is it merged into the branch you work on, and has it reached `main`?
- **Why isn't this pull request merging?** Failing checks, a conflict, a missing review, a draft.

## What it promises

<table>
<tr>
<td width="50%" valign="top">

**👁️ It never changes a repository**<br>
No checkout, commit, merge, push, stash or delete. Every command goes through a strict allowlist of read-only Git and GitHub CLI calls, checked before anything starts; anything else is refused. The one other thing it starts is your browser, and only to open a pull request's page on github.com when you click it. Fetching happens only when you press its button, and only updates the copies of your GitHub branches on this PC (no local branches, tags or submodules). A repository's own settings can't make Overlook start a program: hooks, signature verifiers and the file-system monitor are off for every Git command.

**🤝 It doesn't get in the way**<br>
Other tools can work in the same folders. Reads take no optional locks (`GIT_OPTIONAL_LOCKS=0`), never start a file-watching daemon, and Git only ever runs inside your chosen folders.

</td>
<td width="50%" valign="top">

**🔑 It never touches your token**<br>
It uses your existing GitHub CLI sign-in. It never reads, stores or shows a token, and strips credentials out of any URL Git or GitHub prints.

**❔ Unknown never looks fine**<br>
When data is old, or couldn't be read, it says so. Offline is shown as unknown, not as working, and every problem comes with what to do about it.

</td>
</tr>
</table>

## How it works

```mermaid
flowchart LR
    UI[Screens<br/>React + TypeScript] -- "a few named commands" --> CMD[Tauri commands]
    CMD --> SRC[Sources<br/>readers, settings]
    SRC --> RUN[Runner]
    RUN -- "checked by" --> POL[Read-only policy]
    RUN --> GIT[(git)]
    RUN --> GH[(GitHub CLI)]
    SRC --> CORE[Core<br/>pure parsers and rules]
```

- **Core** is pure Rust: the read-only policy, credential stripping, the folder rules, parsers for what Git and the GitHub CLI print (`git status`, branches, remotes, pull requests and checks), the rules for what blocks a pull request and where a branch lives, whether it's merged and whether it reached main, and the lane layout of the commit graph. No processes, no files, fully unit-tested.
- **Sources** are the only place a process starts or a file is read. Readers are tested against temporary repositories the tests create, never real ones, with a fake GitHub CLI so tests never call GitHub. Paths are resolved before any read, so nothing outside your chosen folders is ever touched, even through a junction.
- **The window can call only a short list of commands**, each one listed and granted on purpose. It cannot start processes, touch files or open links itself; the only link Overlook opens is a pull request's own page on github.com.
- **Screens** never parse Git output; they get typed data and show loading, empty and error states for every view.

Built with [Tauri 2](https://tauri.app/), Rust, React, TypeScript, TanStack Query, Vitest and Playwright.

## Build it

Needs Windows 10 or 11, [Git for Windows](https://git-scm.com/), the [GitHub CLI](https://cli.github.com/) (signed in with `gh auth login`), Node 22+, and Rust with the Visual Studio C++ build tools. The repository pins the Rust version.

```bash
npm ci
npm run tauri dev        # run the app
npm run check            # everything CI runs: policy, format, lint, types, Rust and UI tests, screens
```

## Roadmap

Built one part at a time: a part ships only when it is finished, reviewed and tested.

| | Milestone | What it covers |
|:-:|---|---|
| ✅ | **M0 · Foundation** | Project, read-only command runner, tools check, app shell, dark and light themes, the Setup screen |
| ✅ | **M1 · Repositories** (v0.2.0) | Find repositories under your folders, local status, repository cards, GitHub counts |
| ✅ | **M2 · Pull requests** (v0.3.0) | Pull requests and checks, what blocks each one, denser screens |
| ✅ | **M3 · Branches** (v0.4.0) | The branch table with search, filters and sorting, worktrees in their repository, and the Fetch button |
| ✅ | **M4 · Commit graph** (v0.5.0) | Coloured history lanes for every branch, with branch and tag labels |

### Later

- Actions such as deleting merged branches, always confirmed and restorable.
- Notifications, and a landing queue: what is merging and what is next.

## About the pictures

Screenshots are rendered by the Playwright tests in [`e2e/`](e2e/) from made-up sample data, never from real repositories or accounts.
