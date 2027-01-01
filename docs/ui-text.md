# Texts for players

These rules are for every text that a player sees: labels, buttons, messages, empty states, the setup, and messages beside the clock. The product is Netlane, the users are gamers, the languages are English and Bahasa Indonesia, and the support contact is `SUPPORT` in `src/about.rs`. The command line and the documents are for experts and may be technical.

## Where the texts are

- English stands in the code, inside `tr("...")` or `tr!("{game} is open", game = name)`. It is also the key for the translation.
- Bahasa Indonesia is in `locales/id.toml`. `cargo test` fails for a text that is missing there, is no longer used, or breaks the rules that a program can check.
- Errors have two texts. `Error::for_player` is for the window, and `Display` is for the command line and the report. Call `report::remember` with the error itself, so that the details are not lost.
- The setup has its texts twice in `tools/installer.nsi`, as `LangString`.
- List new and changed texts in the pull request.

## Voice

- Write as a professional team speaking to a customer: calm, clear, respectful.
- "We" is the product team, "you" is the user. In Bahasa Indonesia "kami" and "Anda", never "kita" or "kamu".
- Never "I", the developer's name, or any mention of AI or agents as the author. About names the people, because the licence and the contributors need it.
- "We" when the team is responsible: errors, support, updates, policies. "We couldn't save your changes. Please try again."
- "Our team" only when a person will really act.
- No "we" for routine actions and results: "Changes saved", not "We have saved your changes".
- Never invent team size, departments, response times or human review.

## What to say

- What happened, and whether the player's data is safe if it could be at risk.
- What to do next.
- The consequence, before something is deleted, sent or otherwise permanent.
- How long it takes, if that is known.
- Formats and limits, before they are needed.
- Why a permission or a personal detail is needed.

## What to leave out

- Stack traces, names of errors, raw codes, addresses of services, names of services.
- Names of fields, internal values and IDs.
- Notes of developers, placeholders, details of the implementation.

## Labels

- Buttons: verb and object, such as "Apply changes". Not "OK", "Submit" or "Yes". "Cancel" closes a question.
- Fields: a short noun. A hint inside the field is never the only label.
- Sentence case. No exclamation marks, emojis, jokes or slang.
- Everyday words. Technical words such as jitter or hop stand only under "Technical details".

One word for one thing:

| Word | Bahasa Indonesia | Meaning |
|---|---|---|
| Delete | Hapus | It is gone for good, and we ask first |
| Remove | Hapus dari daftar | Taken off a list, can be added again |
| Close | Tutup | A program or a window |
| Choose | Pilih | A game or a server. Not "pick" |
| Check for updates | Periksa pembaruan | Not "look for" |
| Route | Rute | The way to the server |
| Your home network, your internet, the game server | Jaringan rumah Anda, internet Anda, server game | The three places where lag can come from |

## Patterns

| State | Pattern | Example |
|---|---|---|
| Loading | What is happening | "Checking your connection..." |
| Empty | What belongs here, and the action | "No games in your history yet" |
| Success | The result | "Changes applied" |
| Validation | How to fix it | "Enter only the file name of the program, for example game.exe." |
| Error | The problem and the next step | "We couldn't reach the server. Check your internet connection and your firewall, then try again." |
| Confirm delete | Object and consequence | "Delete this game from your history? This can't be undone." Buttons: "Delete game", "Cancel" |

Never blame the player.

## Before you finish

1. Would somebody who uses Netlane for the first time understand every text?
2. Does every error give a next step?
3. Does every claim match what the program does?
4. Do the words match the other pages?
5. Is the text in both languages, and did you look at both?
