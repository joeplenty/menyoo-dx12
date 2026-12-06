# Menu navigation

Long menus have fixed pages of up to 14 rows. The footer shows the current
page and total (for example, `Page 2/4`). Both Classic and Modern styles use
the same page boundaries for rendering and mouse selection.

Use **LB/RB** (PlayStation **L1/R1**), **Q/E**, or **Page Up/Page Down** to
change pages. Page navigation wraps and keeps the selected row when possible,
skipping divider rows. Normal up/down navigation and submenu Back still work.
Paging is inactive during text entry and keybind capture.

## Search All Options

Search the option names, descriptions and menu paths across categories. Queries
are case-insensitive, match all supplied words, and accept `money` for `cash`.
Submit the query to build a cached list of up to 100 matches; rendering the
results does not rescan the menu tree every frame.

Selecting a match opens its original menu and highlights the option. It does
not execute the matched action. Back returns to the search results. Run the
search again if the game catalog changes. Existing category-specific searches
remain available.

## Favourites

The main menu begins with **Favourites**, **Search All Options**, then the usual
categories. Highlight an option or search result and press **X** (PlayStation
**Square**) or **Home** to add/remove it. The on-screen hint changes to
Unfavourite for an entry already saved. The same shortcut removes an entry
from the Favourites list, including an unavailable one.

Selecting a favourite opens and highlights its original option without
executing it. Use its normal controls to toggle or adjust it there.

The list persists in `MenuFavourites.tsv` inside the configured Menyoo data
directory. It is separate from teleport/location `Favourites.ini` bookmarks.
Entries store symbolic menu/action identities and labels, not executable
commands or saved row numbers. Changed or unavailable options show a message
instead of dispatching a different action. Saves replace the list atomically;
failed saves leave the in-memory list unchanged, and an unreadable existing
file is preserved. Up to 256 favourites are supported. Ctrl+OpenKey reloads
the list with the existing configuration reload.
