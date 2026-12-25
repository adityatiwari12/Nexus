# 7. Where downloads come from, and rules for them

Status: accepted, 2026-12-26

## Context

Windows does not record reliably where a file came from. Moving files because of a wrong guess, or before they are complete, would lose the user's trust or data. A browser extension can report what happened, but it hands Nexus input from outside.

## Decision

**Off by default, one folder.** Nexus follows the downloads folder of Windows, or another folder the user names, after the user agrees. Records live in `downloads` in the application data. **Stop following** deletes them and removes the browser connection. Rules stay in `downloads.json`.

**Sources carry how sure they are.** The interface never shows a guess as a fact.

| Evidence | Shown as |
|---|---|
| The extension reported this download, and its path and size match the file | The source, with a check mark |
| The user set it | The source |
| The mark Windows keeps with downloaded files (`Zone.Identifier`), or a name that only one app uses | "Likely" and the source |
| Nothing | Unknown |

Known apps are matched by exact host name or a subdomain, so `chatgpt.com.example.net` is not ChatGPT. Any other site goes by its host name. Full addresses are never stored: the extension already cuts them, and Nexus reads only the host names from the mark. A record belongs to a file identifier and creation time, so the source survives moving and renaming.

**The extension** (`apps/browser-extension`) uses native messaging. **Connect browsers** writes a host manifest to the application data and names it in the registry of the current user for Chrome and Edge. The browser then starts `nexus-desktop.exe` with the identifier of the extension. In that mode the program opens no window. It reads messages of at most 64 KB, checks them against a fixed shape and puts them in an inbox folder. It can't do anything else, whatever the message says. The extension asks for `downloads` and `nativeMessaging` only, and reports nothing from private windows.

**Rules** (`crates/downloads/src/rules.rs`) are tried in order, and the first that applies counts. A rule suggests a folder, moves by itself, or leaves files alone. A file moves by itself only if all of these hold:

- the rule says so,
- a browser reported the download as complete,
- the file has not changed for 3 seconds and no program has it open for writing,
- it arrived after Nexus began to follow the folder, and was not moved back or left there by the user.

Everything else becomes a suggestion with the reason. Files that were there before are only touched when the user checks a rule against them and accepts the result.

**Moves** stay below the followed folder, never pass through a link, and never replace a file: a taken name gets a number. They go through the same journal as every other operation, so they appear in Activity and can be undone. Files accepted together for one folder are undone together.

## Consequences and limits

- Any program running as the same user could write to the inbox or start the host. The worst it can do is to give a file that exists in the followed folder a wrong source, and have a rule of the user file it.
- The extension is not in a store, so it has to be loaded by hand. Only the public half of its key exists, which fixes its identifier. Publishing it needs a developer account.
- Firefox is not supported. Its extensions need another manifest.
- Only files directly in the followed folder are judged. Rules can't use sizes.
- Folders that a rule created stay after an undo, even if empty.
- "Year" and "month" in a rule mean when Nexus first saw the file. Search still uses the date a file was modified.
