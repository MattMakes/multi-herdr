# Config reference

Browse every canonical key Herdr reads from `config.toml` in a flat, filterable list. For setup guidance and the reasoning behind these options, see [Configuration](/tui/docs/configuration/).

Print the full commented default config at any time:

```bash
herdr --default-config
```

Custom command bindings (`[[keys.command]]`) are user-defined tables and are not listed per key here; see [Custom command keybindings](/tui/docs/configuration/#custom-command-keybindings).

211 keys

## General

-   `onboarding`boolean default `unset`

    Show first-run setup on startup. Missing or true shows onboarding; continuing from onboarding writes onboarding = false.

## Server

-   `server.allow_unelevated_clients`boolean default `false`

    Windows only: allow ordinary clients from the same account to control an elevated server and its administrator panes. Applies at server startup and requires a restart; config reload does not change access. The --allow-unelevated-clients startup flag enables sharing even when this setting is false.

-   `server.headless_cols`integer default `120`

    Virtual terminal width used for layout and newly created panes when no client is attached. Must be greater than zero.

-   `server.headless_rows`integer default `40`

    Virtual terminal height used for layout and newly created panes when no client is attached. Must be greater than zero.

## Theme

-   `theme.name`string default `"catppuccin"`

    Built-in theme name.

-   `theme.auto_switch`boolean default `false`

    Follow host terminal light/dark appearance and switch between theme names.

-   `theme.dark_name`string default `unset`

    Theme name used when \`auto\_switch\` selects a dark appearance.

-   `theme.light_name`string default `unset`

    Theme name used when \`auto\_switch\` selects a light appearance.

-   `theme.custom.accent`color default `unset`

    Override the accent color token on top of the base theme. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.panel_bg`color default `unset`

    Override the panel\_bg color token on top of the base theme. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.sidebar_bg`color default `unset`

    Set the desktop sidebar background without changing other panel surfaces. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.active_row_bg`color default `unset`

    Set the active Space and focused Agent row background without changing separators or scrollbar tracks. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.selection_bg`color default `unset`

    Set the Navigate-mode cursor row background in the sidebar without changing other selection surfaces. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.surface0`color default `unset`

    Override the surface0 color token on top of the base theme. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.surface1`color default `unset`

    Override the surface1 color token on top of the base theme. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.surface_dim`color default `unset`

    Override the surface\_dim color token on top of the base theme. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.overlay0`color default `unset`

    Override the overlay0 color token on top of the base theme. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.overlay1`color default `unset`

    Override the overlay1 color token on top of the base theme. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.text`color default `unset`

    Override the text color token on top of the base theme. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.subtext0`color default `unset`

    Override the subtext0 color token on top of the base theme. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.mauve`color default `unset`

    Override the mauve color token on top of the base theme. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.green`color default `unset`

    Override the green color token on top of the base theme. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.yellow`color default `unset`

    Override the yellow color token on top of the base theme. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.red`color default `unset`

    Override the red color token on top of the base theme. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.blue`color default `unset`

    Override the blue color token on top of the base theme. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.teal`color default `unset`

    Override the teal color token on top of the base theme. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.peach`color default `unset`

    Override the peach color token on top of the base theme. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.accent`color default `unset`

    Override the accent color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.panel_bg`color default `unset`

    Override the panel\_bg color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.sidebar_bg`color default `unset`

    Override the sidebar\_bg color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.active_row_bg`color default `unset`

    Override the active\_row\_bg color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.selection_bg`color default `unset`

    Override the selection\_bg color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.surface0`color default `unset`

    Override the surface0 color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.surface1`color default `unset`

    Override the surface1 color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.surface_dim`color default `unset`

    Override the surface\_dim color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.overlay0`color default `unset`

    Override the overlay0 color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.overlay1`color default `unset`

    Override the overlay1 color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.text`color default `unset`

    Override the text color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.subtext0`color default `unset`

    Override the subtext0 color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.mauve`color default `unset`

    Override the mauve color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.green`color default `unset`

    Override the green color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.yellow`color default `unset`

    Override the yellow color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.red`color default `unset`

    Override the red color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.blue`color default `unset`

    Override the blue color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.teal`color default `unset`

    Override the teal color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.light.peach`color default `unset`

    Override the peach color token when auto\_switch selects a light appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.accent`color default `unset`

    Override the accent color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.panel_bg`color default `unset`

    Override the panel\_bg color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.sidebar_bg`color default `unset`

    Override the sidebar\_bg color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.active_row_bg`color default `unset`

    Override the active\_row\_bg color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.selection_bg`color default `unset`

    Override the selection\_bg color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.surface0`color default `unset`

    Override the surface0 color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.surface1`color default `unset`

    Override the surface1 color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.surface_dim`color default `unset`

    Override the surface\_dim color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.overlay0`color default `unset`

    Override the overlay0 color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.overlay1`color default `unset`

    Override the overlay1 color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.text`color default `unset`

    Override the text color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.subtext0`color default `unset`

    Override the subtext0 color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.mauve`color default `unset`

    Override the mauve color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.green`color default `unset`

    Override the green color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.yellow`color default `unset`

    Override the yellow color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.red`color default `unset`

    Override the red color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.blue`color default `unset`

    Override the blue color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.teal`color default `unset`

    Override the teal color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

-   `theme.custom.dark.peach`color default `unset`

    Override the peach color token when auto\_switch selects a dark appearance. Applied after theme.custom. Accepts hex, named colors, rgb(r,g,b), or reset aliases.

## Terminal

-   `terminal.default_shell`string default `""`

    Executable used for new interactive panes. Empty means SHELL, then /bin/sh; on Windows, pwsh.exe when present on PATH, otherwise powershell.exe.

-   `terminal.shell_mode`enum default `"auto"`

    Startup mode for new interactive pane shells. `auto``login``non_login`

-   `terminal.new_cwd`enum default `"follow"`

    CWD policy for new interactive panes, tabs, and workspaces. `follow``home``current``path`

-   `terminal.kitty_graphics`boolean default `true`

    Render pane images in Kitty graphics-compatible outer terminals. Applications use the standard Kitty graphics protocol through pane terminal output; the external socket pane-overlay API is no longer available. Set false to disable graphics rendering. Restart the server or reattach the client after changing it. In remote sessions, server configuration controls Kitty graphics parsing while local client configuration controls outer-terminal output.

## Updates

-   `update.channel`enum default `"stable" ("preview" for Windows preview builds)`

    Update channel used by background version checks and herdr update. Stable Windows builds default to stable; existing Windows preview installs stay on preview until explicitly switched. Homebrew, mise, and Nix installs ignore the preview channel. `stable``preview`

-   `update.version_check`boolean default `true`

    Check herdr.dev for new Herdr versions in the background.

-   `update.manifest_check`boolean default `true`

    Check herdr.dev for remote agent-detection manifest updates in the background. Bundled manifests and local overrides still apply.

## Keybindings

-   `keys.prefix`keybinding default `"ctrl+b"`

    Prefix key(s) to enter prefix mode (e.g. "ctrl+b", "f12", "esc", or an array to accept several).

-   `keys.help`keybinding default `"prefix+?"`

    Open keybinding help.

-   `keys.settings`keybinding default `"prefix+s"`

    Open settings.

-   `keys.new_workspace`keybinding default `"prefix+shift+n"`

    Create a new workspace.

-   `keys.new_worktree`keybinding default `"prefix+shift+g"`

    Create a Git worktree from the selected workspace.

-   `keys.open_worktree`keybinding default `unset`

    Open an existing Git worktree from the selected workspace. Unset by default.

-   `keys.remove_worktree`keybinding default `unset`

    Delete the selected managed worktree checkout after confirmation. Unset by default.

-   `keys.rename_workspace`keybinding default `"prefix+shift+w"`

    Rename the selected workspace.

-   `keys.close_workspace`keybinding default `"prefix+shift+d"`

    Close the selected workspace.

-   `keys.workspace_picker`keybinding default `"prefix+w"`

    Open the workspace navigation surface.

-   `keys.goto`keybinding default `"prefix+g"`

    Open the session navigator.

-   `keys.navigate_workspace_up`keybinding default `"up"`

    Move workspace selection up in navigate mode.

-   `keys.navigate_workspace_down`keybinding default `"down"`

    Move workspace selection down in navigate mode.

-   `keys.navigate_pane_left`keybinding default `"h"`

    Focus the pane to the left in navigate mode. Left arrow is always an alias.

-   `keys.navigate_pane_down`keybinding default `"j"`

    Focus the pane below in navigate mode.

-   `keys.navigate_pane_up`keybinding default `"k"`

    Focus the pane above in navigate mode.

-   `keys.navigate_pane_right`keybinding default `"l"`

    Focus the pane to the right in navigate mode. Right arrow is always an alias.

-   `keys.detach`keybinding default `"prefix+q"`

    Detach the current client from its Herdr server.

-   `keys.reload_config`keybinding default `"prefix+shift+r"`

    Reload config.toml in the running app/server.

-   `keys.open_notification_target`keybinding default `"prefix+o"`

    Focus the currently visible notification target.

-   `keys.previous_workspace`keybinding default `unset`

    Select the previous workspace. Unset by default.

-   `keys.next_workspace`keybinding default `unset`

    Select the next workspace. Unset by default.

-   `keys.previous_agent`keybinding default `unset`

    Focus the previous agent shown in the agent panel. Unset by default.

-   `keys.next_agent`keybinding default `unset`

    Focus the next agent shown in the agent panel. Unset by default.

-   `keys.focus_agent`keybinding default `unset`

    Focus an agent by index 1-9. Unset by default.

-   `keys.remote_image_paste`string default `"ctrl+v"`

    Local-client shortcut that sends a clipboard image to a remote Herdr session.

-   `keys.new_tab`keybinding default `"prefix+c"`

    Create a new tab in the active workspace.

-   `keys.rename_tab`keybinding default `"prefix+shift+t"`

    Rename the active tab.

-   `keys.previous_tab`keybinding default `"prefix+p"`

    Select the previous tab.

-   `keys.next_tab`keybinding default `"prefix+n"`

    Select the next tab.

-   `keys.move_tab_previous`keybinding default `unset`

    Move the active tab one position toward the front. Unset by default.

-   `keys.move_tab_next`keybinding default `unset`

    Move the active tab one position toward the back. Unset by default.

-   `keys.switch_tab`keybinding default `"prefix+1..9"`

    Switch to tab 1-9.

-   `keys.switch_workspace`keybinding default `unset`

    Switch to workspace 1-9 from prefix mode. Unset by default.

-   `keys.close_tab`keybinding default `"prefix+shift+x"`

    Close the active tab.

-   `keys.rename_pane`keybinding default `"prefix+shift+p"`

    Rename the focused pane.

-   `keys.edit_scrollback`keybinding default `"prefix+e"`

    Open the focused pane scrollback in $EDITOR.

-   `keys.clear_pane`keybinding default `unset`

    Clear the focused pane screen and scrollback, keeping the current cursor line and its visible soft-wrapped rows. Sends no input to the running program and does nothing on the alternate screen (for example, Vim). Unset by default; for example, clear\_pane = "prefix+ctrl+k".

-   `keys.copy_mode`keybinding default `"prefix+["`

    Enter keyboard copy mode for the focused pane.

-   `keys.focus_pane_left`keybinding default `"prefix+h"`

    Focus the pane to the left.

-   `keys.focus_pane_down`keybinding default `"prefix+j"`

    Focus the pane below.

-   `keys.focus_pane_up`keybinding default `"prefix+k"`

    Focus the pane above.

-   `keys.focus_pane_right`keybinding default `"prefix+l"`

    Focus the pane to the right.

-   `keys.swap_pane_left`keybinding default `"prefix+shift+h"`

    Swap the focused pane with the pane to the left.

-   `keys.swap_pane_down`keybinding default `"prefix+shift+j"`

    Swap the focused pane with the pane below.

-   `keys.swap_pane_up`keybinding default `"prefix+shift+k"`

    Swap the focused pane with the pane above.

-   `keys.swap_pane_right`keybinding default `"prefix+shift+l"`

    Swap the focused pane with the pane to the right.

-   `keys.cycle_pane_next`keybinding default `"prefix+tab"`

    Cycle to the next pane.

-   `keys.cycle_pane_previous`keybinding default `"prefix+shift+tab"`

    Cycle to the previous pane.

-   `keys.last_pane`keybinding default `unset`

    Focus the last focused pane across workspaces and tabs. Unset by default.

-   `keys.split_vertical`keybinding default `"prefix+v"`

    Split pane vertically (side by side).

-   `keys.split_horizontal`keybinding default `"prefix+minus"`

    Split pane horizontally (stacked).

-   `keys.close_pane`keybinding default `"prefix+x"`

    Close the focused pane.

-   `keys.zoom`keybinding default `"prefix+z"`

    Toggle zoom for the focused pane. The legacy key name \`fullscreen\` is accepted as an alias.

-   `keys.resize_mode`keybinding default `"prefix+r"`

    Enter resize mode.

-   `keys.resize_pane_left`keybinding default `unset`

    Resize the focused pane toward the left. Unset by default.

-   `keys.resize_pane_down`keybinding default `unset`

    Resize the focused pane downward. Unset by default.

-   `keys.resize_pane_up`keybinding default `unset`

    Resize the focused pane upward. Unset by default.

-   `keys.resize_pane_right`keybinding default `unset`

    Resize the focused pane toward the right. Unset by default.

-   `keys.toggle_sidebar`keybinding default `"prefix+b"`

    Toggle sidebar collapse.

-   `keys.indexed.tabs`string default `unset`

    Modifier combo for tab shortcuts 1-9. Unset by default.

-   `keys.indexed.workspaces`string default `unset`

    Modifier combo for workspace shortcuts 1-9. Unset by default.

-   `keys.indexed.agents`string default `unset`

    Modifier combo for agent shortcuts 1-9. Unset by default.

## UI and sidebar

-   `ui.sidebar_width`integer default `26`

    Default expanded sidebar width in columns. Auto-scales based on workspace names.

-   `ui.sidebar_min_width`integer default `18`

    Minimum sidebar width (columns) when expanded.

-   `ui.sidebar_max_width`integer default `36`

    Maximum sidebar width (columns) when expanded.

-   `ui.sidebar_start_collapsed`boolean default `false`

    Start Herdr with the sidebar collapsed. Changes take effect on the next launch.

-   `ui.sidebar_collapsed_mode`enum default `compact`

    Collapsed sidebar presentation. `compact``hidden`

-   `ui.mobile_width_threshold`integer default `64`

    Terminal width at or below which Herdr uses the mobile single-column layout.

-   `ui.mouse_capture`boolean default `true`

    Capture mouse input for Herdr's mouse UI.

-   `ui.copy_on_select`boolean default `true`

    Automatically copy text selected by mouse drag or double-click. When disabled, Ctrl+C or a host-forwarded Cmd+C copies and clears the retained selection.

-   `ui.host_cursor`enum default `auto`

    Host cursor policy. `auto``native``drawn`

-   `ui.right_click_passthrough_modifier`string default `""`

    Modifier that lets right-click gestures pass through to pane apps. Empty disables it. Accepts ctrl, alt, cmd, super, meta, hyper, or a + separated combination; shift is rejected because many terminals reserve Shift+mouse.

-   `ui.redraw_on_focus_gained`boolean default `true`

    Force a full host-terminal redraw when the outer terminal regains focus.

-   `ui.mouse_scroll_lines`integer default `3`

    Lines to scroll per mouse wheel notch.

-   `ui.confirm_close`boolean default `true`

    Ask for confirmation before closing a workspace.

-   `ui.prompt_new_tab_name`boolean default `true`

    Ask for a tab name before creating a new tab.

-   `ui.prompt_new_workspace_name`boolean default `false`

    Ask for a workspace name before interactive TUI creation.

-   `ui.pane_borders`enum default `"auto"`

    Draw borders around split panes. auto draws them only for split panes, always also frames a lone pane (only while pane\_outer\_borders is enabled, since every edge of a lone pane is an outer edge), off disables them. Legacy booleans still parse: true maps to auto and false maps to off. `auto``always``off`

-   `ui.pane_outer_borders`boolean default `true`

    Draw borders along the outside edge of the pane area. Disable with pane gaps disabled for tmux-style internal splitters without an outside frame.

-   `ui.pane_scrollbars`boolean default `true`

    Draw interactive scrollbars beside terminal panes. Disable to reclaim the scrollbar column and keep it out of terminal-native selections.

-   `ui.pane_gaps`boolean default `true`

    Keep split panes visually separated instead of sharing divider borders.

-   `ui.show_agent_labels_on_pane_borders`boolean default `false`

    Show agent labels in split pane borders when no manual pane label is set.

-   `ui.hide_tab_bar_when_single_tab`boolean default `false`

    Hide the tab row when the workspace has one tab.

-   `ui.tab_bar_position`enum default `"top"`

    Place the desktop tab row above or below the terminal panes. `top``bottom`

-   `ui.tab_bar_right`array default `[]`

    Configure ordered right-aligned tab bar entries. Supported types are zoom, hostname, datetime, text, and command. `zoom``hostname``datetime``text``command`

-   `ui.tab_bar_right_separator`string default `" "`

    Text inserted between visible right-aligned tab bar entries.

-   `ui.window_title`string default `"{hostname}: {workspace}"`

    Title Herdr writes to the terminal it runs in. Tokens: {hostname}, {workspace}, {tab}, {pane}, {terminal\_title}. Empty leaves the outer title alone.

-   `ui.agent_panel_sort`enum default `"spaces"`

    Agent sidebar ordering. Saved values are "spaces" or "priority"; "workspaces" is accepted as an alias for "spaces". `spaces``priority`

-   `ui.status_indicators`enum default `"dots"`

    Choose compact color dots or distinct static symbols for agent states. `dots``symbols`

-   `ui.sidebar.agents.row_gap`integer default `0`

    Blank terminal rows between expanded Agent sidebar entries. Set to 1 to restore the previous spacing.

-   `ui.sidebar.agents.rows`list of token rows default `[["state_icon", "machine", "workspace", "tab"], ["agent"]]`

    Default expanded Agent sidebar layout. Entries may be token strings or inline { token, fg, bold, dim, rules } style tables. Text-valued built-ins and $name metadata tokens accept up to 16 ordered rules using equals, contains, starts\_with, gt, or lt; the first match overrides specified styles. Text conditions optionally accept ignore\_case for ASCII matching; numeric conditions require full finite numbers. state\_icon accepts fixed styles only. At most 16 rows and 16 tokens per row.

-   `ui.sidebar.agents.rows_by_agent`table of token rows default `{}`

    Complete Agent-row overrides keyed by strict canonical agent id. Agents without an override use ui.sidebar.agents.rows.

-   `ui.sidebar.spaces.row_gap`integer default `0`

    Blank terminal rows between worktree groups and unrelated top-level Spaces. Worktree parents and their indented children remain packed.

-   `ui.sidebar.spaces.rows`list of token rows default `[["state_icon", "workspace"], ["branch", "git_status"]]`

    Expanded Space sidebar layout. Entries may be token strings or inline { token, fg, bold, dim, rules } style tables. Text-valued built-ins and $name metadata tokens accept up to 16 ordered rules using equals, contains, starts\_with, gt, or lt; the first match overrides specified styles. Text conditions optionally accept ignore\_case for ASCII matching; numeric conditions require full finite numbers. state\_icon and git\_status accept fixed styles only. At most 16 rows and 16 tokens per row.

-   `ui.accent`color default `"cyan"`

    Accent color for highlights, borders, and navigation UI. Accepts hex (#89b4fa), named colors (cyan, blue), or RGB (rgb(137,180,250)).

## Notifications

-   `ui.toast.delivery`enum default `"off"`

    Popup notification delivery. off disables popups, herdr shows in-app toasts, terminal asks the outer terminal for a desktop notification, system asks the OS notification service directly. `off``herdr``terminal``system`

-   `ui.toast.delay_seconds`integer default `1`

    Seconds to wait before sending finished or needs-input agent notifications. Herdr notifies only if the pane is still in the same state when the delay expires. 0 is instant; valid values are 0 through 3600.

-   `ui.toast.herdr.position`enum default `"bottom-right"`

    In-app toast position, relative to the full Herdr frame. `top-left``top-right``bottom-left``bottom-right`

-   `ui.toast.clipboard.enabled`boolean default `true`

    Show the copied-to-clipboard popup after a mouse copy.

-   `ui.toast.clipboard.position`enum default `"bottom-center"`

    Copied-to-clipboard popup position. `top-left``top-center``top-right``bottom-left``bottom-center``bottom-right`

## Sound

-   `ui.sound.enabled`boolean default `true`

    Play sounds when agents change state in background workspaces.

-   `ui.sound.path`path default `unset`

    Optional mp3 file path used for all notification sounds. Relative paths are resolved from the config file's directory.

-   `ui.sound.done_path`path default `unset`

    Optional mp3 file path for "done" notifications. Relative paths are resolved from the config file's directory.

-   `ui.sound.request_path`path default `unset`

    Optional mp3 file path for "request" notifications. Relative paths are resolved from the config file's directory.

-   `ui.sound.agents.pi`enum default `"default"`

    Sound override for detected Pi agents. `default``on``off`

-   `ui.sound.agents.claude`enum default `"default"`

    Sound override for detected Claude Code agents. `default``on``off`

-   `ui.sound.agents.codex`enum default `"default"`

    Sound override for detected Codex agents. `default``on``off`

-   `ui.sound.agents.gemini`enum default `"default"`

    Sound override for detected Gemini CLI agents. `default``on``off`

-   `ui.sound.agents.cursor`enum default `"default"`

    Sound override for detected Cursor Agent CLI agents. `default``on``off`

-   `ui.sound.agents.devin`enum default `"default"`

    Sound override for detected Devin agents. `default``on``off`

-   `ui.sound.agents.agy`enum default `"default"`

    Sound override for detected Agy agents. `default``on``off`

-   `ui.sound.agents.cline`enum default `"default"`

    Sound override for detected Cline agents. `default``on``off`

-   `ui.sound.agents.open_code`enum default `"default"`

    Sound override for detected OpenCode agents. `default``on``off`

-   `ui.sound.agents.github_copilot`enum default `"default"`

    Sound override for detected GitHub Copilot CLI agents. `default``on``off`

-   `ui.sound.agents.kimi`enum default `"default"`

    Sound override for detected Kimi Code CLI agents. `default``on``off`

-   `ui.sound.agents.kiro`enum default `"default"`

    Sound override for detected Kiro agents. `default``on``off`

-   `ui.sound.agents.droid`enum default `"off"`

    Sound override for detected Droid agents. `default``on``off`

-   `ui.sound.agents.amp`enum default `"default"`

    Sound override for detected Amp agents. `default``on``off`

-   `ui.sound.agents.grok`enum default `"default"`

    Sound override for detected Grok CLI agents. `default``on``off`

-   `ui.sound.agents.hermes`enum default `"default"`

    Sound override for detected Hermes Agent agents. `default``on``off`

-   `ui.sound.agents.kilo`enum default `"default"`

    Sound override for detected Kilo Code CLI agents. `default``on``off`

-   `ui.sound.agents.qodercli`enum default `"default"`

    Sound override for detected Qoder CLI agents. `default``on``off`

-   `ui.sound.agents.qwen`enum default `"default"`

    Sound override for detected Qwen Code agents. `default``on``off`

-   `ui.sound.agents.letta`enum default `"default"`

    Sound override for detected Letta Code agents. `default``on``off`

-   `ui.sound.agents.maki`enum default `"default"`

    Sound override for detected Maki agents. `default``on``off`

-   `ui.sound.agents.muse`enum default `"default"`

    Sound override for detected Muse agents. `default``on``off`

## Session

-   `session.resume_agents_on_restore`boolean default `true`

    Resume supported AI-agent panes into their native conversation sessions when restoring a Herdr session.

-   `session.startup_per_agent_delay_ms`integer default `100`

    Milliseconds between automatic agent restores after a server restart. The first agent starts without this delay; 0 disables spacing. Does not delay manual launches or explicit terminal attaches. Restart the server to apply.

## Worktrees

-   `worktrees.directory`string default `"~/.herdr/worktrees"`

    Root directory under which Herdr creates <repo>/<branch-slug> checkouts.

## Remote

-   `remote.manage_ssh_config`boolean default `true`

    Add keepalive fallbacks and private connection reuse for \`herdr --remote\`. Set false to run plain ssh unchanged.

## Advanced

-   `advanced.scrollback_limit_bytes`integer default `10000000`

    Maximum scrollback buffer size in bytes retained per pane terminal. The legacy key name \`scrollback\_lines\` is accepted as an alias.

## Experimental

-   `experimental.allow_nested`boolean default `false`

    Allow launching herdr inside an existing herdr pane.

-   `experimental.kitty_graphics`boolean default `unset`

    Deprecated compatibility key for terminal.kitty\_graphics. Existing true and false values remain supported; terminal.kitty\_graphics takes precedence when both are set.

-   `experimental.pane_history`boolean default `false`

    Persist pane screen history to session-history.json.

-   `experimental.reveal_hidden_cursor_for_cjk_ime`boolean default `false`

    Expose the focused pane's cursor anchor to the outer terminal even when the pane requested \`?25l\`, so macOS native input methods keep tracking the candidate window when TUIs paint their own cursor (Claude Code, pi, codex, etc.). Default: false. When the pane reports no cursor position, falls back to the pane's top-left so a stable IME anchor is always available. Trade-off when enabled: an extra hardware cursor will be visible in the outer terminal for apps that hide the cursor without painting a replacement (vim normal mode, etc.). See #149.

-   `experimental.cjk_ime_agents`list of strings default `[]`

    Restrict \`reveal\_hidden\_cursor\_for\_cjk\_ime\` to focused panes whose detected agent matches one of these names (case-insensitive). Empty list means apply to any focused pane. Unknown agent names are ignored; if the list contains no valid names, the reveal does not apply. Accepted names: pi, claude, codex, gemini, cursor, devin, cline, opencode, copilot, kimi, kiro, droid, amp, grok, hermes, kilo, qodercli, qoder, qwen, qwen-code, letta, letta-code, maki.

-   `experimental.cjk_ime_cursor_shape`enum default `"steady_block"`

    Cursor shape rendered for the IME anchor when \`reveal\_hidden\_cursor\_for\_cjk\_ime\` is enabled. `block``steady_block``underline``steady_underline``bar``steady_bar`

-   `experimental.switch_ascii_input_source_in_prefix`boolean default `false`

    While prefix mode is active, temporarily switch the host input source to an ASCII-capable mode so prefix commands are read as ASCII even when an IME is active, then restore the previous input source when prefix mode exits. On macOS this selects the ASCII-capable keyboard layout; on Windows it switches the IME to English (ASCII) input. Windows support is currently limited to the Korean IME; with an IME for any other language, the input source is left unchanged. macOS and Windows only; a no-op elsewhere and a best-effort no-op if the switch fails.

No keys match this filter.
