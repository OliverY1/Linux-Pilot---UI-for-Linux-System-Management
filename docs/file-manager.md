# File manager

The **File Manager** page browses and edits files in two confined roots:

- **Home (`~`)** (default on File Manager): the signed-in Linux user's home
  directory (e.g. `/home/<username>`). Operations run in a short-lived helper
  worker that drops privileges to that user's real UID, GID and supplementary
  groups, so the Linux kernel enforces normal Unix permissions and newly created
  files belong to that user.
- **Managed files** (`file_root`, `/srv/linuxpilot/files` in the package; default
  on the **Permissions** page): the shared server-managed directory where
  privileged mode, ownership and POSIX ACL editors apply.

Every path is relative to the active root and confined by `cap-std` directory
handles; symbolic links are shown but never followed outside the root.

Its interaction design follows [Strata](https://github.com/lgse/strata), the
keyboard-first Linux desktop file manager (MIT licence): Columns, Icons and List
views, keyboard movement, fuzzy filtering and a preview pane. LinuxPilot's
implementation is its own, written for the browser and for LinuxPilot's confined
file API. No Strata code or libraries are included.

## Layout

- **Toolbar:** back, forward and parent folder; the location bar (click a part to
  go there, click the empty space or press Ctrl+L to type a path); the filter;
  the view switch; hidden files, preview pane, refresh and the keyboard reference;
  Upload, New folder and New file.
- **Places:** the file root and the folders you pinned. Pins are kept in this
  browser.
- **Views:**
  - **Columns** shows one column per folder from the root down, plus the contents
    of the folder under the cursor, as in Strata and macOS Finder. ← and → move
    between folders.
  - **Icons** is a grid of large icons.
  - **List** is a table with size, kind, modification time, permissions and owner.
    Click a column heading to sort; folders always come first.
- **Preview pane:** details of the selected item (size, modification time, mode,
  owner and group by name, location), the first 400 lines of a text file up to
  1 MiB, images up to 4 MiB, and how many items a folder holds.
- **Status bar:** folder and file counts, the selection and its size, and the
  absolute path of the file root.

View, sort order, hidden files, the preview pane and pins are remembered in this
browser.

## Working with files

| Action | How |
| --- | --- |
| Select | Click; Ctrl+click adds or removes; Shift+click selects a range |
| Open | Double-click or Enter. Folders open; text up to 1 MiB opens in the editor; images show in the preview; other files up to 4 MiB download |
| Context menu | Right-click, Shift+F10 or the Menu key |
| Copy, cut, paste | Ctrl+C, Ctrl+X, Ctrl+V, or the context menu. Pasting a copy next to its original names it “name (copy).ext”; nothing is ever replaced |
| Move | Drag items onto a folder, a part of the location bar or a pinned place. Hold Ctrl or Alt to copy instead |
| Upload | Drop files from your computer onto the view or onto a folder, or use Upload. Each file can be up to 1 MiB; you are asked before an existing file is replaced |
| Rename | F2 or the context menu |
| Delete | Delete or the context menu, after a confirmation. There is no trash; folders must be empty. In Managed files, deleting a regular file up to 1 MiB saves a pre-delete snapshot in revision history |
| New folder / file | F7 / Shift+F4, the toolbar or the background context menu |
| Edit | The editor saves with Ctrl+S. If the file changed on disk after you opened it, nothing is overwritten and you can reload |
| Revision history | **History** (file context menu, preview pane, or editor) and **Folder revisions** (toolbar or background context menu) in Managed files let you inspect and restore prior versions or deleted files up to 1 MiB |
| Permissions, owner, ACL | Context menu of a regular file or directory in Managed files. These go through the privileged helper (optionally recursively) and are shown for review before they run |

## Keyboard

The file list must have focus. On macOS, Cmd works wherever Ctrl is listed.

| Keys | Action |
| --- | --- |
| ↑ ↓ ← → | Move the cursor; in Columns, ← and → leave and enter folders |
| Shift + arrows, Home, End, Page Up/Down | Extend the selection |
| Enter | Open |
| Backspace, Alt+↑ | Parent folder |
| Alt+← / Alt+→ | Back / forward |
| Letters | Jump to the first name that starts with what you type |
| Ctrl+A | Select all |
| Escape | Clear the filter, then the selection |
| Ctrl+F, / | Filter this folder |
| Ctrl+L | Type a location |
| Ctrl+C / Ctrl+X / Ctrl+V | Copy, cut, paste |
| F2 | Rename |
| Delete | Delete |
| F7 / Shift+F4 | New folder / new text file |
| F5 | Refresh |
| Space | Show or hide the preview pane |
| Ctrl+H | Show or hide hidden files |
| Alt+1 / Alt+2 / Alt+3 | Columns / Icons / List |
| ?, F1 | Keyboard reference |

## Fuzzy filter

The filter keeps the items whose names contain the typed characters in order,
ignoring case, and ranks them: the text at the start of a word part first
(“readme” finds `README.md` and `notes-readme.txt`), then initials and runs
(“lp” ranks `linux-pilot.conf` above `helpers.conf`). Matched characters are
highlighted.

## Limits

These come from the server's file API and its security model:

- Folders hold at most 2,000 listed entries; a notice says when there are more.
- Text editing and uploads are limited to 1 MiB, downloads and copies to 4 MiB.
- Only files can be copied; folders can be moved and renamed, but not copied.
- Saving or uploading over a file keeps its permissions, owner, group and ACL
  entries. A file that belongs to another account can only be saved if it gives
  the LinuxPilot service write access; LinuxPilot never changes its owner to save
  it. New files are private to the service (mode 0600).
- Mode, owner and POSIX ACL inspection and changes apply in Managed files to
  regular single-link files and directories, with optional recursive application
  bounded to 2,000 entries and depth 32 via step-by-step `O_NOFOLLOW`
  traversal; symlinks, hardlinks (`nlink > 1`), special files, setuid/setgid
  bits, and world-write (`0o002`) remain prohibited. When applying recursively,
  directories automatically receive `+x` wherever read permission is granted.
- There is no trash bin, and Home (`~`) scope has no file revision history. In
  Managed files, edits, overwrite uploads, deletes, and restores on regular
  single-link files up to 1 MiB automatically store up to 10 revisions per path
  (64 MiB global cap); files larger than 1 MiB are edited or deleted without
  saving a revision.
