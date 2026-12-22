MENYOO DX12 - Language Packs Folder (menyooStuff\languages\)
============================================================

HOW TO SWITCH LANGUAGES:
- Open Menyoo DX12 in-game (F7 or RB/R1 + D-Pad Down).
- Go to Settings -> Menu Language and press Left/Right to cycle live between
  English (built-in, 0.00 ms bypass) and any *.json pack installed in this folder.
- Your choice is saved automatically in menyooStuff\menyooConfig.ini (`[ui] language`).
- Press Ctrl + F7 at any time to hot-reload edited or newly added language packs.

INCLUDED LANGUAGE PACKS (11 LANGUAGES TOTAL):
- en-US.json  -> English Complete Master Template (leave untouched for 0.00 ms built-in English)
- de-DE.json  -> Deutsch
- es-ES.json  -> Español
- fa-IR.json  -> فارسی (Persian, drawn right to left)
- fr-FR.json  -> Français
- it-IT.json  -> Italiano
- pt-BR.json  -> Português (BR)
- ru-RU.json  -> Русский (RU)
- tr-TR.json  -> Türkçe
- zh-CN.json  -> 简体中文
- zh-TW.json  -> 繁體中文 (Traditional Chinese)

HOW TO CREATE YOUR OWN LANGUAGE PACK:
1. Copy `en-US.json` (which contains every menu label, title, prompt & footer
   description) to `<code>.json` such as `pl-PL.json` or `ja-JP.json`.
2. Edit `"code"`, `"name"`, and translate the values under `"strings"` using UTF-8.
   (Leave the English keys on the left side untouched!)
3. Missing keys automatically fall back to English — partial translations work cleanly.

RIGHT-TO-LEFT LANGUAGES (Persian, Arabic, Hebrew, Urdu...):
- A pack whose "code" starts with ar, fa, he, ur, ps, sd, ug, yi, dv or ckb is drawn
  right to left: rows, header, footer, description box, toasts and the text box are
  mirrored automatically. Nothing else needs setting.
- Write values as plain text. Each value is laid out by the standard Unicode
  Bidirectional Algorithm: a value whose first letter is right-to-left reads right to
  left, a value that starts with an English word or a number reads left to right.
- Add an invisible mark only where the plain text would show in the wrong order, and
  only the standard ones:
    U+200F (RLM)  at the start of a right-to-left value that begins with English or a
                  number, or beside a sign that lands on the wrong side;
    U+200E (LRM)  after an English or number run that a sign must stay with
                  (for example `#0` in `پریست \u200e#0`);
    U+202A ... U+202C (LRE ... PDF) around a longer English run with its own signs.
  In the .json file a mark can be the character itself or the escape \u200f / \u200e.
- Game names (vehicles, brands, weapons, places, characters, missions) can stay in
  English; they are shown in the right order inside right-to-left text.
