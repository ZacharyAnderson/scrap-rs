# scrap

A CLI note-taking and todo app with a TUI, tag-based organization, and LLM-powered summaries.

## Requirements

- Rust (1.85+)
- A terminal editor (`$EDITOR`, or it will detect nvim/vim/vi/nano/emacs)

Optional:

- `ANTHROPIC_API_KEY` environment variable for the summarize feature

## Install

```sh
git clone <repo-url> && cd scrap-rs
cargo install --path .
```

This installs the `scrap` binary to `~/.cargo/bin/`.

## Usage

### TUI

Run `scrap` with no arguments to launch the interactive TUI.

```sh
scrap
```

**Layout:** Note list and tag panel on the left, markdown preview on the right.

#### Notes View (default)

| Key | Action |
|-----|--------|
| `j` / `k` | Navigate notes |
| `/` | Search notes |
| `c` | Create a new note |
| `Enter` | Open selected note in editor |
| `Tab` | Cycle focus: note list → tag panel → preview |
| `:` | Enter command mode |
| `T` | Switch to Todos view |
| `q` | Quit |

**Command mode (`:`):**

| Key | Action |
|-----|--------|
| `o` | Open selected note in your editor |
| `a` | Add a new note |
| `t` | Add/remove tags on selected note |
| `s` | Summarize selected note (requires API key) |

#### Todos View

Press `T` from Notes view to toggle into Todos view.

| Key | Action |
|-----|--------|
| `j` / `k` | Navigate todos |
| `/` | Search todos |
| `c` | Create a new todo (title → priority → tags) |
| `Enter` | Toggle done/open status |
| `d` | Delete selected todo |
| `Tab` | Switch focus to tag panel |
| `T` | Switch back to Notes view |
| `q` | Quit |

**Creating a todo:** Press `c`, then:
1. Type the title and press `Enter`
2. Select priority: `1` = high, `2` = med, `3` = low
3. Type space-separated tags (with autocomplete) and press `Enter`

#### Tag Panel

Navigate to the tag panel with `Tab`. Tags are scoped to the current view (note tags in Notes view, todo tags in Todos view).

| Key | Action |
|-----|--------|
| `j` / `k` | Navigate tags |
| `Enter` | Toggle tag filter (supports multiple) |
| `Tab` | Move to next focus area |
| `Esc` | Clear all filters, return to list |

#### Tag Autocomplete

When adding or editing tags, suggestions appear based on existing tags:

| Key | Action |
|-----|--------|
| `Tab` | Accept highlighted suggestion |
| `↑` / `↓` | Navigate suggestions |

#### Preview Pane

Press `Tab` to cycle into the preview pane (Notes view only), then use vim-style navigation:

| Key | Action |
|-----|--------|
| `j` / `k` | Scroll one line |
| `Ctrl+d` / `Ctrl+u` | Scroll half page down/up |
| `gg` / `G` | Go to top / bottom |
| `V` | Enter visual line mode |
| `y` | Yank selection (visual mode, copies to clipboard) |
| `Tab` | Toggle note/summary view |
| `Esc` | Exit visual mode or return to note list |

### Note Commands

```sh
scrap add <name> [tags...]      # Create a new note (opens editor)
scrap open <name>               # Edit an existing note
scrap delete <name>             # Delete a note
scrap edit-tag --add <name> [tags...]     # Add tags
scrap edit-tag --delete <name> [tags...]  # Remove tags
scrap find [query]              # Launch TUI with optional search
```

Note names can contain spaces when quoted:

```sh
scrap add "my note name" tag1 tag2
scrap open "my note name"
```

### Todo Commands

```sh
scrap todo add <title> [-p PRIORITY] [-t TAGS...] [-n NOTIFY]
scrap todo list [--all] [--tag TAG] [--priority PRIORITY]
scrap todo done <title>
scrap todo edit <title> [--name NEW] [--priority P] [--tags T...] [--notify N] [--no-notify]
scrap todo rm <title>
```

**Examples:**

```sh
scrap todo add "fix login bug" -p high -t backend auth
scrap todo add "review PR" -n 2h               # notify in 2 hours
scrap todo add "standup" -n 9:00am              # notify at 9am today
scrap todo list                                 # open todos only
scrap todo list --all                           # include completed
scrap todo list --tag backend --priority high   # filtered
scrap todo done "fix login bug"
scrap todo edit "review PR" --priority low --no-notify
scrap todo rm "review PR"
```

**Priority:** `low`, `med` (default), `high`

**Notify times:** Relative (`30m`, `2h`, `1d`) or absolute (`9:00am`, `14:30`)

### Piped / Programmatic Commands

These commands read from stdin and write to stdout, making them suitable for scripts and external tools.

```sh
echo "note content" | scrap write <name> [tags...]   # Create or update a note from stdin
scrap read <name>                                     # Print note content to stdout
scrap list [--tag TAG]                                # List note names, one per line
echo "extra content" | scrap append <name>            # Append stdin to an existing note
```

Names with spaces work here too:

```sh
echo "content" | scrap write "my note" tag1
scrap read "my note"
```

### Import / Export

Backup and restore notes using JSON format:

```sh
scrap export backup.json              # Export all notes
scrap import backup.json              # Import (append only, skip duplicates)
scrap import backup.json --overwrite  # Import (replace all notes)
```

## Summarize Feature

Summarize uses the Anthropic API to generate markdown summaries of your notes. Summaries are cached in the database and marked stale when you edit a note.

To enable, add your API key to your shell config:

```sh
echo 'export ANTHROPIC_API_KEY=your_key_here' >> ~/.zshrc
source ~/.zshrc
```

In the TUI, press `:s` on a selected note to generate or view a summary.

## Data

All data is stored in a SQLite database at `~/.scrap/scrap.db`. Notes and todos share the same database and tag namespace.

## Releasing

To publish a new version to Homebrew:

1. Update the version in `Cargo.toml`
2. Commit the change:
   ```sh
   git add Cargo.toml
   git commit -m "chore: bump version to X.Y.Z"
   ```
3. Create and push a tag:
   ```sh
   git tag vX.Y.Z
   git push origin master --tags
   ```
4. The [homebrew-scrap](https://github.com/ZacharyAnderson/homebrew-scrap) repository has a GitHub Action that polls for new tags hourly and automatically updates the formula. You can also trigger it manually from the Actions tab.

Users can then update via:
```sh
brew update && brew upgrade scrap
```
