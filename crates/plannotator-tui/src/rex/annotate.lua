-- Rex Annotate: review documents, code changes and your agent's replies in plannotator-tui,
-- and send the feedback back to the agent as its next message.
--
-- Written by `plannotator-tui rex install`; run that again after upgrading plannotator-tui.
-- Load it from ~/.config/rex/init.lua, then run `rex config reload`:
--
--   require("plannotator.annotate").setup{}
--
-- Options, all optional:
--   placement = "tab" | "split" | "popup"
--                                   where reviews open: a full-size tab of their own, a split
--                                   beside the pane, or a popup over it; default: [rex]
--                                   placement in plannotator-tui's config, else a tab
--   toggle = true                   with popups: an action's key also hides and shows the
--                                   review it opened (see Toggle below)
--   keys = { annotate_gate = "ctrl+cmd+a", annotate_last = false }
--                                   change, add or drop keys; keys = false binds none. A key
--                                   given here to any action takes it from a default. A key
--                                   you rex.bind yourself wins when it comes after setup{}.
--                                   A table gives the key its own options:
--                                   annotate_last = { key = "shift+cmd+o", placement = "popup" };
--                                   without key, the action keeps its default key (an
--                                   action with no default key needs one)
--   bin = "/path/to/plannotator-tui"
--   resume = false                  don't let Rex reopen reviews after a restart; by default
--                                   setup trusts plannotator-tui reviews under your home folder
--
-- Options per key: a key bound with placement or toggle uses them over setup's own:
--
--   rex.bind("shift+cmd+o", "annotate_last", { placement = "popup", toggle = true })
--
-- Toggle: the first press opens the review in a popup. A press while the popup has focus
-- minimizes it, and the review keeps running; any Annotate key with toggle does, pressed in a
-- popup the module remembers. A press in the pane it reviews brings it back with focus, unless
-- that key's placement is a tab or a split: it opens one. Each pane keeps one popup per action,
-- so another action's key opens a second review beside a minimized one. The module remembers
-- its popups until Rex reloads its config. A Rex without session.set_layer_state opens a review
-- on every press in the pane; a minimize Rex refuses shows Rex's error and opens nothing.

local M = {}

-- The plannotator-tui that wrote this file. Rex runs actions with a bare PATH, so the path is
-- absolute.
M.bin = @BIN@

-- Keys bound unless setup says otherwise. Rex for Mac binds none of them by default.
M.keys = {
  annotate_last = "shift+cmd+o",
  annotate_newest = "alt+shift+cmd+o",
  annotate_open = "ctrl+cmd+o",
  annotate_review_pick = "ctrl+cmd+p",
}

-- Each action reviews the focused pane: the agent in it, its folder, its repository's changes,
-- or its output.
M.actions = {
  { name = "annotate_last", title = "Annotate: Agent's Last Reply", args = { "last" },
    description = "Review the agent's recent replies and send feedback back." },
  { name = "annotate_newest", title = "Annotate: Agent's Newest Reply", args = { "last", "--newest" },
    description = "Review the agent's newest reply, without the picker." },
  { name = "annotate_open", title = "Annotate: Documents Here", args = { "open" },
    description = "Review the Markdown files in the pane's folder and send feedback to its agent." },
  { name = "annotate_gate", title = "Annotate: Documents Here, with Approve", args = { "open", "--gate" },
    description = "Review the pane's folder with an Approve button, and send the decision to its agent." },
  { name = "annotate_terminal", title = "Annotate: Pane Output", args = { "terminal" },
    description = "Review the pane's recent output and send feedback to its agent." },
  { name = "annotate_find", title = "Annotate: Newest Markdown File Named Here", args = { "find" },
    description = "Review the newest Markdown file the pane's output names." },
  { name = "annotate_review", title = "Annotate: Review Changes", args = { "review" },
    description = "Review the uncommitted changes in the pane's git repository and send feedback to its agent." },
  { name = "annotate_review_pick", title = "Annotate: Pick Changes to Review", args = { "review", "--pick" },
    description = "Pick what to review in the pane's git repository (uncommitted, unstaged, staged, a recent commit) and send feedback to its agent." },
}

-- Whether an app ran the action, from one of its keys or its palette, and so can be asked to
-- show a tab: it performs the actions the run queues for it once the run returns. Run from the
-- CLI (`rex do`), Rex hands queued actions to the CLI, which shows nothing and fails.
local function app_ran(ctx)
  if ctx.client_id == nil or ctx.session_id == nil then return false end
  if rex.client == nil or rex.client.queue == nil then return false end
  return ctx.origin == "key" or ctx.origin == "palette"
end

local function launch(bin, placement, review, ctx)
  if ctx.block_id == nil then error("Annotate: no pane to review", 0) end
  local argv = { bin, "rex" }
  for _, arg in ipairs(review) do argv[#argv + 1] = arg end
  argv[#argv + 1] = "--block"
  argv[#argv + 1] = ctx.block_id
  if ctx.session_id ~= nil then
    argv[#argv + 1] = "--session"
    argv[#argv + 1] = ctx.session_id
  end
  -- The app shows a tab it ran the action for (see `show`), so it also picks the tab to show
  -- when the review ends and its tab closes. The review then leaves the server's focus alone.
  if app_ran(ctx) and (placement == nil or placement == "tab") then
    argv[#argv + 1] = "--from-app"
  end
  if placement ~= nil then
    argv[#argv + 1] = "--placement"
    argv[#argv + 1] = placement
  end
  -- plannotator-tui opens the review pane and exits; the review runs in that pane. For a
  -- popup it prints the popup's floating layer ID, for a tab the tab's window ID, and nothing
  -- else.
  local r, err = rex.exec(argv, { timeout = 20 })
  if r == nil then error("Annotate: cannot run " .. bin .. ": " .. tostring(err), 0) end
  if not r.ok then
    local message = (r.stderr or ""):gsub("^%s+", ""):gsub("%s+$", "")
    if message == "" then message = "Annotate: plannotator-tui exited with status " .. tostring(r.code) end
    error(message, 0)
  end
  local out = r.stdout or ""
  return out:match("^(layer:%S+)%s*$"), out:match("^(window:%S+)%s*$")
end

-- Show a review's new tab, `window`, in the app that ran the action. The server has made it
-- the active tab, but Rex for Mac keeps its own selected tab and changes it only by its own
-- actions, such as session.select. No Remote Control is needed: the app runs it itself. Only a
-- tab launch prints a window ID, so only a tab is shown this way. When the tab closes, the app
-- goes back to the tab you used before it.
local function show(ctx, window)
  if window == nil or not app_ran(ctx) then return end
  pcall(rex.client.queue, "session.select", { session_id = ctx.session_id, window_id = window })
end

-- The review popups toggle opened, by the pane they review and the action that opened them:
-- each popup's floating layer ID, as the launch printed it.
M.popups = {}

local function popup_key(block, name) return block .. " " .. name end

-- The floating layers of a session view, by ID.
local function floating(view)
  local layers = {}
  for _, w in ipairs(view.windows or {}) do
    for _, layer in ipairs(w.layers or {}) do
      if layer.kind == "floating" then layers[layer.layer_id] = layer end
    end
  end
  return layers
end

-- Whether a layer of the view holds `block`.
local function holds(layer, block)
  for _, b in ipairs(layer.blocks or {}) do
    if b.block_id == block then return true end
  end
  return false
end

-- Set a popup's layer state: true, or false and Rex's message. A Rex without
-- session.set_layer_state answers false too.
local function set_state(layer, state, focus)
  local ok, result, err = pcall(rex.session.set_layer_state, { layer_id = layer, state = state, focus = focus })
  if not ok then return false, tostring(result) end
  if result == nil then return false, tostring(err) end
  return true
end

-- With toggle on, before a launch: minimize the remembered popup that has focus, whatever
-- Annotate key is pressed in it, or bring back, with focus, the one this action opened over the
-- focused pane. A press whose placement is not a popup brings nothing back. True when it did
-- either; false to open a review.
function M.toggle(name, ctx, placement)
  local view = rex.session.view{}
  if view == nil then return false end
  local layers = floating(view)
  for key, layer in pairs(M.popups) do
    if layers[layer] == nil then M.popups[key] = nil end -- the review has ended
  end
  for _, layer in pairs(M.popups) do
    if holds(layers[layer], ctx.block_id) then
      local ok, message = set_state(layer, "minimized")
      -- Launching from here would review the review: say why instead.
      if not ok then error("Annotate: cannot minimize the review: " .. message, 0) end
      return true
    end
  end
  if placement ~= nil and placement ~= "popup" then return false end
  local layer = M.popups[popup_key(ctx.block_id, name)]
  return layer ~= nil and (set_state(layer, "normal", true))
end

-- Run an action: `args` are the key's own, which win over setup's `opts`.
local function run(bin, opts, action, ctx, args)
  args = args or {}
  local placement = args.placement or opts.placement
  local toggle = args.toggle
  if toggle == nil then toggle = opts.toggle end
  if not toggle or ctx.block_id == nil then
    local _, window = launch(bin, placement, action.args, ctx)
    show(ctx, window)
    return
  end
  if M.toggle(action.name, ctx, placement) then return end
  local layer, window = launch(bin, placement, action.args, ctx)
  if layer ~= nil then M.popups[popup_key(ctx.block_id, action.name)] = layer end
  show(ctx, window)
end

-- The scope flags a code review reports after its folder, which Rex keeps when it reruns one.
M.review_flags = {
  ["--pick"] = "keep", ["--staged"] = "keep", ["--unstaged"] = "keep",
  ["--base"] = { "keep", values = 1 }, ["--commit"] = { "keep", values = 1 }, ["--pr"] = { "keep", values = 1 },
}

-- Rex reruns a review after a restart only when a rule trusts the command it reported. A review
-- names its program bare when PATH finds it by that name, and by its path otherwise.
function M.trust_reviews(bin)
  -- A Rex without Program Resume has neither; the actions and keys still load.
  if rex.set == nil or rex.match == nil then return end
  local programs = { "plannotator-tui" }
  if bin ~= "plannotator-tui" then programs[2] = bin end
  for i, program in ipairs(programs) do
    local suffix = i == 1 and "" or "-path"
    rex.set("resume.trust.plannotator-annotate" .. suffix, { command = { program, rex.match.under("~") } })
    rex.set("resume.trust.plannotator-annotate-review" .. suffix, {
      command = { program, "review", rex.match.under("~") },
      flags = M.review_flags,
    })
  end
end

function M.setup(opts)
  opts = opts or {}
  local bin = opts.bin or M.bin

  for _, action in ipairs(M.actions) do
    rex.action{
      name = action.name,
      title = action.title,
      description = action.description,
      category = "Annotate",
      keywords = "plannotator review annotate feedback agent",
      -- What a key may pass. plannotator-tui checks the placement when a review opens.
      args = { placement = "string?", toggle = "boolean?" },
      run = function(ctx, args) run(bin, opts, action, ctx, args) end,
    }
  end

  -- After the actions, and guarded: a Rex that rejects a rule still gets the actions and keys.
  if opts.resume ~= false then pcall(M.trust_reviews, bin) end

  if opts.keys == false then return end
  local mine = opts.keys or {}
  -- A key the setup gives any action is theirs: a default on the same key steps aside.
  local taken = {}
  for name, value in pairs(mine) do
    local key = M.binding(name, value)
    if key then taken[M.key_id(key)] = true end
  end
  local function sorted(t)
    local names = {}
    for name in pairs(t) do names[#names + 1] = name end
    table.sort(names)
    return names
  end
  -- Defaults first, then the setup's own, each in name order, so the same setup binds the
  -- same way every time. `rex keymap` reports a key bound to an action that doesn't exist.
  for _, name in ipairs(sorted(M.keys)) do
    local key = M.keys[name]
    if mine[name] == nil and not taken[M.key_id(key)] then rex.bind(key, name) end
  end
  for _, name in ipairs(sorted(mine)) do
    local key, args = M.binding(name, mine[name])
    if key and args then
      rex.bind(key, name, args)
    elseif key then
      rex.bind(key, name)
    end
  end
end

-- An entry of setup's keys as a key and that key's own options: a key alone, false, or a table
-- of key, placement and toggle. A table without a key keeps the action's default key, and is an
-- error for an action that has none.
function M.binding(name, value)
  if type(value) ~= "table" then return value, nil end
  local key = value.key or M.keys[name]
  if key == nil then
    error("Annotate: keys." .. name .. " has no default key: give it one, as { key = \"...\" }", 0)
  end
  return key, { placement = value.placement, toggle = value.toggle }
end

-- A key as one string whatever its spelling: `Cmd+Ctrl+P` and `ctrl+cmd+p` are one key.
function M.key_id(key)
  local parts = {}
  for part in key:lower():gsub("%s+", ""):gmatch("[^+]+") do parts[#parts + 1] = part end
  local last = table.remove(parts)
  table.sort(parts)
  parts[#parts + 1] = last
  return table.concat(parts, "+")
end

return M
