# Haibara

Haibara is Malaysia's search bar, its Spotlight. It finds apps and files, opens
settings, runs actions and answers sums and unit conversions.

![Haibara with the results of a search](images/haibara.webp)

## Use it

### Open and close it

1. Press Super+Space. A glass bar opens over whatever is on screen.
2. Type. Results show under the bar as you go.
3. Press Super+Space again, or Escape, to close it. Escape first clears what you
   typed, and from Files, Actions or Clipboard it goes back to the search.

Drag the bar from its magnifier or its rim to move it. It keeps its place.

### Find apps and files

1. Type part of a name, or words that are inside a document. Each word is looked
   for on its own, in the name and in the content.
2. Choose with ↑ and ↓ and press Return to open. What you chose stays chosen
   while more files arrive and move the rows; if it goes away, the first row is
   the one that opens.
3. To look only at one kind, start with `/pdf`, `/images`, `/documents`,
   `/presentations`, `/spreadsheets`, `/music`, `/videos` or `/folders`.
4. The last row searches the same words in Fushi, the file manager.

### Do a sum or convert a unit

Type it and read the answer. Return or Super+C copies it.

| Type | Answer |
|---|---|
| `120 × 1.08` | `129.6` |
| `(2+3)*4`, `2^3`, `√144`, `50%*8` | `20`, `8`, `12`, `4` |
| `32 ft to m` | `9.7536 m` |
| `25 lbs` | `11.339809 kg`: without a second unit it takes the usual one |
| `98.6F` | `37 °C` |
| `1,000*3`, `0,125*8` | `3000`, `1`: a comma groups thousands or marks the decimals |

It knows units of length, mass, volume and temperature. A comma groups thousands
only when one to three digits that do not start with 0 stand before it and three
after it, as in 1,000,000; otherwise it marks the decimals. In a number with commas
and dots, the last of them marks the decimals.

### Keys on a result

| Key | Does |
|---|---|
| ↑ ↓, Return | Choose and open. |
| Super+Return, Super+R | Show a file in Fushi. |
| Super+I | Open the file's Info window. |
| Super+C | Copy a file or an answer. |
| Space, after an arrow key | Show a file in Quick Look, a panel beside the bar with its thumbnail, kind, size and age. |
| Tab, on an app or a folder | Narrow the search to that app's file kinds or that folder. |
| ↑ in an empty field | Recall the last search. |
| Escape | Clear, then close. |
| Super+1 to Super+4 | Open Apps, Files, Actions and Clipboard, as the four buttons that show beside the empty field do. |

### Browse every app

![The Apps view as a grid](images/haibara-apps.webp)

1. Open Haibara and press Super+1. The Dock's Apps icon opens the same view.
2. The first row holds the recent apps, then come the installed ones. Click one
   to open it.
3. Choose a category above to narrow the list. The categories scroll sideways.
4. The «…» button at the end of the field shows the apps as a grid or as a list.

Drag an app out of the view to [keep it in the Dock](dock.md).

Malaysia's own tools stand last, under the title Other. They are the apps whose
id starts with `org.malaysia.`, but not Fushi and System Settings. A category
shows no Other section.

### Browse files, actions and the clipboard

- **Files** (Super+2) shows filters by kind over Suggestions and Recents.
- **Actions** (Super+3) lists what Haibara can run, grouped by app. Typing
  filters it. A normal search finds the same actions, with «— Run».
- **Clipboard** (Super+4) only says that Haibara keeps no clipboard history.

| Actions | Examples |
|---|---|
| Shortcuts | Dark Mode, Wi‑Fi and Bluetooth on or off, Lock Screen, Sleep, Restart, Shut Down, Log Out. The last three show their [alert](system-windows.md#restart-shut-down-or-log-out). |
| System Settings | Each pane and sub-pane. |
| Apps | Every `[Desktop Action]` of an app's desktop entry, such as a new window. |

### Choose what it finds

![Settings, Haibara](images/settings-haibara.webp)

Settings › Haibara has these options:

| Option | What it does |
|---|---|
| Clear Search History… | Forgets your past searches and what you opened from them, after you click Clear. |
| Actions, Apps, Files, Calculator, Folders, System Settings | The kinds of results that show, under Results from System. All are on at first. |
| Index files | Reads your folders to find files, and says how many items it has. Off, the ones already read are still found and only changes are added. On at first. |
| Search Privacy… | The folders that are never searched. |

![Settings, Search Privacy](images/settings-haibara-search-privacy.webp)

In Search Privacy, click Add Folder… and choose one. The − button beside a folder
lets Haibara search it again. Each change builds the index anew.

## How it is built

```mermaid
flowchart LR
  key["Super+Space<br/>malaysia-compositor"] -->|"Toggle"| ui["malaysia-shell haibara<br/>org.malaysia.Haibara"]
  ai["AI app<br/>malaysia-mcp"] -->|"search, run_action"| ui
  ui -->|"CreateQuery"| daemon["haibarad<br/>org.malaysia.Haibara1"]
  fushi["Fushi"] -->|"CreateQuery"| daemon
  daemon -->|"Added, Gathered"| ui
  folders["Your folders"] -->|"fanotify, inotify"| daemon
  daemon <-->|"names, words, journal"| cache["~/.cache/malaysia/haibara"]
  daemon -->|"paths on stdin"| extract["haibara-extract<br/>Landlock, seccomp"]
  extract -->|"text on stdout"| daemon
```

The bar and the index are two programs. The index works all the time and must
stay small; the bar draws glass and is seldom open. So a crash of one does not
take the other, and Fushi searches the same index without the bar.

### The bar

- The code is `crates/shell/src/haibara/`: `hits.rs` gathers the results,
  `rank.rs` orders them, `calc.rs` answers sums, `actions.rs` lists the actions
  and `apps_view.rs` draws the apps. It is drawn on the Overlay layer.
- The compositor calls `Toggle` on `org.malaysia.Haibara`, and
  `malaysia-shell haibara --toggle` does the same. The first call of a session
  starts it and it then stays running, so a session that never searches saves
  its memory, about 136 MB.
- `org.malaysia.Haibara.desktop`, hidden from the apps, gives it its name and
  icon in Settings.
- Each action has an id: `wifi`, `lock`, `org.malaysia.Settings/displays`,
  `<app-id>/<action-id>`. AI apps get `search` and `run_action`; see [Tools for
  AI apps](ai-tools.md).
- Its glass follows the Liquid Glass slider of [Appearance](settings/appearance.md).
  Its tone is the regular glass at the slider's place, and its blur goes from
  10.5 points at the clear end to 17 in light and 24 in dark at the tinted one.
- The typing caret takes the color of the text, not the accent.
- Its place is in `~/.config/malaysia/haibara-position`. The last 64 opened
  items and 16 searches are in `~/.local/share/malaysia/haibara-history`.

### Search service

`haibarad` (`crates/haibara/`) is one process per user. It keeps names, kinds,
sizes, dates and `user.xdg.tags`, and the words of documents. It skips hidden
items, `/nix`, other users' homes, and network, FUSE, kernel and snapshot file
systems. Its settings are in [`haibara.domain`](configuration.md#haibara).

- **Reading folders.** Two threads at idle CPU and I/O priority read them. No
  new crawl starts on battery, while paused, or during a game when [Game
  Mode](settings/game-mode.md) pauses indexing.
- **Staying current.** fanotify, the kernel's notice of changed files, keeps it
  up to date, and inotify where fanotify refuses. Each takes up to 80 % of the
  user's limit. Folders past both are checked every 15 minutes.
- **On disk.** One file per volume lives in `$XDG_CACHE_HOME/malaysia/haibara/`
  (folder 0700, files 0600), with a journal beside it.
- **The journal.** Each change is appended there at once. The journal is merged
  into the file when the service stops, when it passes 8 MiB, or when more than
  a quarter of the entries are of items that are gone. Merging writes the whole
  file, so it waits for a size and not for a time, as
  [SQLite's log](https://www.sqlite.org/wal.html#automatic_checkpoint) does.
- **At start** the journal is replayed, a torn last record is dropped and only
  folders whose time stamp changed are read again. An older
  `$XDG_CACHE_HOME/malaysia/search/` and `search.domain` are renamed to
  `haibara/` and `haibara.domain`.

This brings the index up to date, prints every match and a line of numbers on
stderr:

```sh
haibarad --locate [--prefix] [--files] [--folders] [--tag TAG] \
  [--predicate QUERY] [--in FOLDER] [--tags] [WORDS…]
```

### Reading documents in a sandbox

A document can come from anyone, and a crafted one can take over the program
that parses it. So `haibarad` never parses one. It starts `haibara-extract`, a
small program beside its own that can read those files and nothing else.
Spotlight's own importers had a hole of this kind: CVE-2025-31199, Sploitlight.

```mermaid
sequenceDiagram
  participant D as haibarad
  participant X as haibara-extract
  D->>D: wait until idle, on mains power, load low
  D->>X: start with limits, up to 32 documents
  X->>X: open the documents
  X->>X: Landlock and seccomp close the rest
  X-->>D: Ready, with the sandbox it got
  loop each document
    X-->>D: Begin, then its text in a checked frame
  end
  X-->>D: Done, and it exits
  D->>D: fold the words and store them
```

- **What is read.** Plain text (`.txt`), Markdown, HTML, RTF, PDF, docx, xlsx,
  pptx, odt, ods, odp and EPUB, through BarrierKit's `simple`. Nothing inside a
  repository, a folder under the crawl root that holds `.git` or `.hg`.
- **When.** Only while the index is idle, the system's load is below half its
  CPUs, on mains power and not paused.
- **How much.** Up to 32 documents or 32 MiB a batch. Paths go in on stdin and
  text comes back on stdout, in length-checked frames of at most 1 MiB of text
  per document.

| Limit of the extractor | Value |
|---|---|
| Priority | nice 19, idle CPU and I/O |
| CPU, memory | 30 s, 256 MiB of address space |
| Time | killed after 10 s on one document or 60 s for the batch |
| Files | no writes and no core dumps |
| Packages | at most 16 MiB per part and 64 MiB per file |
| XML and RTF | stop at 256 levels |

- **Landlock**, the kernel's file sandbox, lets it read only the documents it
  has opened. From Landlock ABI 4 it also has no TCP, and from ABI 6 no signals
  or abstract sockets outside it. It sets `no_new_privs` first.
- **seccomp**, a filter of system calls, allows only reading, memory and exit,
  writes to stdout and stderr, and no executable memory.
- Without one of the two it runs and `Sandbox` says it is degraded. Without both
  it does not run.
- **Quarantine.** A document that crashes the child or runs out its time twice
  is left alone until its size or modification time changes.
- **The words**, folded for case and accents, go in a second file per volume,
  `.words`, through the same journal. It holds at most 8 million word
  occurrences and 20 000 distinct words per document.

### D-Bus interface

`org.malaysia.Haibara1` at `/org/malaysia/Haibara1`, in
`crates/haibara/src/service.rs`. Paths travel as bytes (`ay`). Sandboxed callers
(a `/.flatpak-info` in the caller's root) get `AccessDenied`.

| Member | Signature | Does |
|---|---|---|
| `CreateQuery` | `a{sv}` → `o` | Takes the keys below; all must hold. Returns a query object; subscribe to its signals before the call. A predicate that does not parse or names what the index cannot compare is `InvalidArgs`, with the reason and the character. |
| `Tags` | `ay` → `(bas)` | The tags inside a folder, or every tag for an empty path; `false` when the index does not cover it. |
| `FolderSizes` | `aay` → `a(ayttt)` | Bytes, bytes on disk and items of each covered folder. |
| `Rebuild` | | Forgets the index and crawls again. |
| `State`, `Indexed`, `Pending` | `s`, `t`, `t` | `idle`, `crawling` or `paused`; names indexed; folders queued. |
| `ContentState`, `ContentIndexed`, `ContentPending`, `ContentQuarantined` | `s`, `t`, `t`, `t` | `idle`, `extracting`, `paused`, `disabled` or `full`; documents whose words are indexed; documents waiting; documents quarantined. |
| `Sandbox` | `s` | `unknown` until the first batch, `confined`, `degraded: no landlock`, `degraded: no seccomp` or `refused: no landlock or seccomp`. |

| Key of `CreateQuery` | Type | Values |
|---|---|---|
| `text` | `s` | the words |
| `mode` | `s` | `contains`, `prefix` |
| `kinds` | `as` | `file`, `folder`, `link`, `other` |
| `tag`, `predicate` | `s` | a tag; a [predicate](#predicates) |
| `scope` | `ay` | a folder |

The query object (`org.malaysia.Haibara1.Query`) sends its signals to its caller
only:

- `Added` and `Changed` (`a(aystx)`: path, kind, size, modification time in
  nanoseconds) and `Removed` (`aay`), at most 200 rows each;
- then `Gathered` (`tb`: total, and whether the index covers the whole scope and
  every match was sent);
- then live changes, at most four times a second: a rename or a move is
  `Removed` and `Added`, a new size, date or tag is `Changed`;
- `Failed` (`ss`) when its scope goes away.

A query holds at most 10 000 rows, the ones with the shortest names. `Stop` ends
it, as does the caller leaving the bus. A caller has at most 64 queries.

### Predicates

A predicate is Spotlight's query language, such as `kMDItemFSName == "*x*"cdw`,
read by `crates/haibara/src/index/predicate.rs`:

- `*` and `?` are wildcards; `c`, `d`, `w` ignore case, ignore accents, match at
  word and CamelCase starts.
- `==`, `!=`, `<`, `<=`, `>`, `>=`, `InRange(a, low, high)`, `&&`, `||`, `!` and
  parentheses.
- Dates are `$time.now(±s)`, `$time.today(±days)`, `$time.yesterday`,
  `$time.this_week(±n)`, `$time.this_month(±n)`, `$time.this_year(±n)`,
  `$time.iso(2026-12-13)` or seconds since 2001, fixed when the query starts.
- The text and the other keys become a predicate too. A predicate is at most
  4096 bytes, 128 comparisons and 32 levels deep.

| Attribute | Compares |
|---|---|
| `kMDItemFSName`, `kMDItemDisplayName` | the name |
| `kMDItemUserTags`, `kMDItemPath` | the tags, the path |
| `*` | the name or a tag |
| `kMDItemContentType`, `kMDItemContentTypeTree` | the kind, from the extension, in Apple's type names |
| `kMDItemFSSize`, `kMDItemFSContentChangeDate` | the size, the date |
| `kMDItemTextContent` | each word of a document, so `kMDItemTextContent == "inform*"cdw` finds «Informe» |
| another `kMDItem…` | matches nothing |

### How it starts

`data/dbus-1/services` and `data/systemd/user` hold the D-Bus service file and
the user unit of `haibarad`: D-Bus starts it at the first question. The unit
keeps it in the background with `background.slice`, `CPUWeight=1`, `IOWeight=1`,
`MemoryHigh=384M` and `MemoryMax=512M`, and `Restart=on-failure` brings it back.
Without a systemd user session D-Bus runs the `Exec` line.

## Limits

Haibara keeps no clipboard history. What else is missing or not verified is in
[ROADMAP.md](../ROADMAP.md).
