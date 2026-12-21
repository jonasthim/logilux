-- SPDX-License-Identifier: GPL-3.0-or-later
local log = Log.open_topic("logilux-eq")
local remote = Core.get_info()
local major, minor = (remote.version or ""):match("^(%d+)%.(%d+)")
if tonumber(major) ~= 1 or tonumber(minor) < 6 then
  return
end

local function valid_instance(instance)
  return type(instance) == "string" and #instance == 32 and instance:match("^[0-9a-f]+$")
end

local function valid_serial(serial)
  return type(serial) == "string" and #serial <= 20 and serial:match("^[1-9][0-9]*$")
end

local function valid_endpoint(name)
  return type(name) == "string" and #name > 0 and #name <= 1024
      and not name:find("%c") and not name:match("^logilux_headphones_")
      and not name:match("^logilux_microphone_")
      and not name:match("^ghub_linux_microphone_")
end

local function write_graph(node, instance, graph)
  -- WirePlumber's own rule allocator starts at zero and increases.
  local order = -268435456 - tonumber(instance:sub(1, 7), 16)
  node:set_params("Props", Pod.Object {
    "Spa:Pod:Object:Param:Props", "Props",
    params = Pod.Struct { "audioconvert.filter-graph." .. order, graph or Pod.None() },
  })
end

local state = State("logilux-eq-leases")
local cookie = tostring(remote.cookie)
local journal = {}
local saved = state:load()
if saved["cookie"] == cookie and saved["graphs"] then
  local records = Json.Raw(saved["graphs"])
  if records:is_object() then
    journal = records:parse()
  end
end

local function save()
  local records = {}
  for serial, lease in pairs(journal) do
    records[serial] = Json.Object { sink = lease.sink, instance = lease.instance, class = lease.class }
  end
  local ok, err = state:save({ cookie = cookie, graphs = Json.Object(records):get_data() })
  if not ok then
    log:warning("Cannot store Logilux EQ leases: " .. tostring(err))
  end
  return ok
end

local nodes = {}
local owners = {}
local pending_microphones = {}
local retirement_queries = {}
local retirement_marker = ImplMetadata("logilux-in-place-mic-retirement-v1")

local function confirm_retired_microphones(err)
  if err then return end
  local retiring = {}
  for serial, lease in pairs(journal) do
    if lease.retired then
      retiring[serial] = lease
      journal[serial] = nil
    end
  end
  if next(retiring) and not save() then
    for serial, lease in pairs(retiring) do
      if lease.class == "Audio/Source" then journal[serial] = lease end
    end
  end
  for _, query in pairs(retirement_queries) do
    local retained = pending_microphones[query.instance] ~= nil
    for _, lease in pairs(journal) do
      retained = retained or lease.instance == query.instance
    end
    if not retained and not query.confirmed then
      retirement_marker:set(0, query.key, nil, query.instance)
      query.confirmed = true
    end
  end
end
local node_manager = ObjectManager {
  Interest {
    type = "node",
    Constraint { "media.class", "=", "Audio/Sink", type = "pw-global" },
    Constraint { "library.name", "=", "audioconvert/libspa-audioconvert", type = "pw" },
  },
  Interest {
    type = "node",
    Constraint { "media.class", "=", "Audio/Source", type = "pw-global" },
    Constraint { "library.name", "=", "audioconvert/libspa-audioconvert", type = "pw" },
  },
}
local client_manager = ObjectManager {
  Interest {
    type = "client",
    Constraint { "logilux.eq.instance", "+", type = "pw" },
  },
  Interest {
    type = "client",
    Constraint { "logilux.mic.instance", "+", type = "pw" },
  },
  Interest {
    type = "client",
    Constraint { "logilux.mic.pending", "+", type = "pw" },
  },
  Interest {
    type = "client",
    Constraint { "logilux.mic.retire-instance", "+", type = "pw" },
  },
}
-- Keep the managers and marker alive for the life of this component.
logilux_eq_component = { node_manager, client_manager }

local function attach_microphone(node)
  local lease = journal[node.properties["object.serial"]]
  if lease and lease.pending_graph and node:get_state() == "running" then
    -- Initial capture negotiation can replace a graph sent before the
    -- adapter has a format. Apply it only when the chosen input is running.
    write_graph(node, lease.instance, lease.pending_graph)
    lease.pending_graph = nil
  end
end

node_manager:connect("object-added", function (_, node)
  local serial = node.properties["object.serial"]
  if serial then
    nodes[serial] = node
  end
  if node.properties["media.class"] == "Audio/Source" then
    node:connect("state-changed", attach_microphone)
  end
end)

node_manager:connect("object-removed", function (_, node)
  local serial = node.properties["object.serial"]
  if serial and nodes[serial] == node then
    nodes[serial] = nil
  end
end)

local function register_effect(client)
  local props = client.properties
  local owner = props["object.serial"]
  local microphone = props["logilux.mic.instance"] ~= nil
  local serial = props[microphone and "logilux.mic.serial" or "logilux.eq.serial"]
  local instance = props[microphone and "logilux.mic.instance" or "logilux.eq.instance"]
  local sink = props[microphone and "logilux.mic.source" or "logilux.eq.sink"]
  local class = microphone and "Audio/Source" or "Audio/Sink"
  if not owner or not valid_serial(serial) or not valid_instance(instance)
      or not valid_endpoint(sink) or journal[serial] or owners[owner] then
    return
  end
  local node = nodes[serial]
  if not node or node.properties["node.name"] ~= sink or node.properties["media.class"] ~= class then
    return
  end
  local controls
  if microphone then
    local raw = props["logilux.mic.controls"]
    if not raw or #raw > 8192 then
      return
    end
    controls = Json.Raw(raw)
    if not controls:is_object() then
      return
    end
    local values = controls:parse()
    if values.control_version ~= 1 and values.control_version ~= 2 then
      return
    end
    for key, value in pairs(values) do
      if not key:match("^[a-z0-9_]+$") or type(value) ~= "number"
          or value ~= value or math.abs(value) > 48000 then
        return
      end
    end
  end
  local lease = { sink = sink, instance = instance, class = class }
  journal[serial] = lease
  if not save() then
    journal[serial] = nil
    return
  end
  owners[owner] = serial
  local label = microphone and "logilux_microphone" or "logilux_equalizer"
  local name = label .. "_" .. instance
  local stereo_microphone = microphone and props["logilux.mic.channels"] == "2"
  if stereo_microphone then
    label = "logilux_stereo_microphone"
  elseif not microphone then
    label = "logilux_stereo_equalizer"
  end
  local graph = {
    nodes = Json.Array { Json.Object {
      type = "ladspa",
      name = name,
      label = label,
      plugin = "liblogilux_pipewire_dsp",
      control = controls,
    } },
  }
  if stereo_microphone or not microphone then
    graph.inputs = Json.Array { name .. ":Left In", name .. ":Right In" }
    graph.outputs = Json.Array { name .. ":Left Out", name .. ":Right Out" }
  end
  graph = Json.Object(graph)
  if microphone then
    lease.pending_graph = graph:get_data()
    attach_microphone(node)
  else
    write_graph(node, instance, graph:get_data())
  end
  log:info(client, "registered Logilux effect lease")
end

client_manager:connect("object-added", function (_, client)
  local props = client.properties
  local owner = props["object.serial"]
  local instance = props["logilux.mic.retire-instance"]
  if instance ~= nil then
    local token = props["logilux.mic.retire-token"]
    if owner and valid_instance(instance) and valid_instance(token) then
      retirement_queries[owner] = { instance = instance, key = "logilux.mic.retired." .. token }
      Core.sync(confirm_retired_microphones)
    end
    return
  end
  local pending = props["logilux.mic.pending"]
  if owner and valid_instance(pending) then
    if pending_microphones[pending] then return end
    pending_microphones[pending] = owner
    client:connect("notify::properties", function ()
      if client.properties["logilux.mic.instance"] == pending then
        register_effect(client)
      end
    end)
  end
  if not pending or props["logilux.mic.instance"] == pending then
    register_effect(client)
  end
end)

client_manager:connect("object-removed", function (_, client)
  local props = client.properties
  local owner = props["object.serial"]
  local query = retirement_queries[owner]
  if query then
    retirement_queries[owner] = nil
    retirement_marker:set(0, query.key, nil, nil)
    return
  end
  local pending = props["logilux.mic.pending"]
  if pending and pending_microphones[pending] == owner then
    pending_microphones[pending] = nil
    Core.sync(confirm_retired_microphones)
  end
  local serial = owners[owner]
  if not serial then
    return
  end
  owners[owner] = nil
  local lease = journal[serial]
  local node = nodes[serial]
  local pending_graph = lease.pending_graph
  lease.pending_graph = nil
  if node and not pending_graph then
    write_graph(node, lease.instance)
  end
  Core.sync(function (err)
    if not err then
      lease.retired = true
      confirm_retired_microphones()
    end
  end)
end)

local function announce_recovered()
  Core.sync(function (err)
    if err then return end
    journal = {}
    if save() then
      local marker = ImplMetadata("logilux-in-place-eq-v2")
      logilux_eq_component[3] = marker
      logilux_eq_component[4] = retirement_marker
      local microphone_receipt = ImplMetadata("logilux-in-place-mic-activation-v1")
      logilux_eq_component[5] = microphone_receipt
      retirement_marker:activate(Features.ALL)
      client_manager:activate()
      marker:activate(Features.ALL)
      microphone_receipt:activate(Features.ALL)
      -- The graph ABI still accepts earlier helpers. Advertise the compatible
      -- versions so an already installed daemon can finish a package upgrade,
      -- while newer helpers can require the additional live-control capability.
      local microphone_policy_version = 8
      for generation = 1, microphone_policy_version do
        for _, name in ipairs({ "logilux-in-place-mic-v", "logilux-in-place-stereo-mic-v" }) do
          local capability = ImplMetadata(name .. generation)
          table.insert(logilux_eq_component, capability)
          capability:activate(Features.ALL)
        end
      end
      log:info("Logilux EQ lease policy loaded")
    end
  end)
end

local function saved_graph_present(node, lease)
  local prefix = (lease.class == "Audio/Source" and "logilux_microphone_"
      or "logilux_equalizer_") .. lease.instance .. ":"
  local observed = false
  for pod in node:iterate_params("Props") do
    local parsed = pod:parse()
    local params = parsed and parsed.properties and parsed.properties.params
    if type(params) == "table" then
      observed = true
      for index = 1, #params, 2 do
        local name = params[index]
        if type(name) == "string" and name:sub(1, #prefix) == prefix then
          return true
        end
      end
    end
  end
  if observed then return false end
end

node_manager:connect("installed", function ()
  if not next(journal) then
    announce_recovered()
    return
  end
  local attempts = 0
  local function recover_journal()
    attempts = attempts + 1
    for serial, lease in pairs(journal) do
      local node = nodes[serial]
      if not node or type(lease) ~= "table" or not valid_instance(lease.instance)
          or lease.sink ~= node.properties["node.name"]
          or (lease.class or "Audio/Sink") ~= node.properties["media.class"] then
        journal[serial] = nil
      else
        local present = saved_graph_present(node, lease)
        local writes = lease.recovery_writes or 0
        if present == false and writes >= 2 then
          -- A second read avoids retiring an entry on a transient Props view.
          if lease.recovery_absent then journal[serial] = nil end
          lease.recovery_absent = true
        else
          lease.recovery_absent = nil
          -- A dormant converter can hide the graph controls until it runs
          -- again. Explicitly remove the stored graph even when its controls
          -- are absent, and allow time for initial links to negotiate first.
          if (present ~= nil or writes < 2)
              and (node:get_state() ~= "suspended" or attempts >= 4) then
            write_graph(node, lease.instance)
            lease.recovery_writes = writes + 1
          end
        end
      end
    end
    if not next(journal) then
      announce_recovered()
      return false
    end
    if attempts == 25 then
      -- Keep the journal and retry less frequently if readback is unavailable.
      -- Do not publish readiness or retire an unconfirmed graph.
      log:warning("Waiting for saved Logilux effect graphs to retire")
      save()
      logilux_eq_component.recovery_timer = Core.timeout_add(2000, recover_journal)
      return false
    end
    return true
  end
  -- A Core.sync alone confirms the message was handled, not that the
  -- converter removed the graph during link renegotiation. Verify and retry.
  logilux_eq_component.recovery_timer = Core.timeout_add(200, recover_journal)
end)
node_manager:activate()

-- Surround runs on the converters of streams directed to the selected sink.
do
  local state = State("logilux-surround-leases")
  local saved = state:load()
  local prior = saved.cookie == cookie and saved.owner or nil
  local remembered = saved.cookie == cookie and saved.graphs and Json.Raw(saved.graphs)
  local applied = remembered and remembered:is_object() and remembered:parse() or {}
  local recovering = {}
  for serial in pairs(applied) do recovering[serial] = true end
  local removing = {}
  local programmed = {}
  local graph_formats = {}
  local lease, receipt
  local marker = ImplMetadata("logilux-in-place-surround-v5")
  local installed = 0
  local ready, scheduled = false, false
  local eq_names = {
    "eq_31", "eq_62", "eq_125", "eq_250", "eq_500", "eq_1000",
    "eq_2000", "eq_4000", "eq_8000", "eq_16000",
  }
  local layouts = {
    ["5.1"] = { "FL", "FR", "FC", "LFE", "RL", "RR" },
    ["7.1"] = { "FL", "FR", "FC", "LFE", "SL", "SR", "RL", "RR" },
  }
  local level_names = { "FL level", "FR level", "FC level", "LFE level", "RL level", "RR level", "SL level", "SR level" }
  local side_channels_51 = { "FL", "FR", "FC", "LFE", "SL", "SR" }
  local streams = ObjectManager { Interest {
    type = "node",
    Constraint { "media.class", "=", "Stream/Output/Audio", type = "pw-global" },
    Constraint { "library.name", "=", "audioconvert/libspa-audioconvert", type = "pw" },
  } }
  local sinks = ObjectManager { Interest {
    type = "node",
    Constraint { "media.class", "=", "Audio/Sink", type = "pw-global" },
  } }
  local links = ObjectManager { Interest { type = "link" } }
  local clients = ObjectManager { Interest {
    type = "client",
    Constraint { "logilux.surround.instance", "+", type = "pw" },
  } }

  local function save()
    local ok, err = state:save {
      cookie = cookie,
      owner = lease and lease.owner or prior or "",
      graphs = Json.Object(applied):get_data(),
    }
    if not ok then log:warning("Cannot store Logilux surround leases: " .. tostring(err)) end
    return ok
  end

  local function fixed(value)
    if type(value) ~= "table" then return value end
    for _, candidate in ipairs(value) do
      if candidate ~= value[1] then return nil end
    end
    return value[1]
  end

  local function has_positions(seen, positions)
    for _, channel in ipairs(positions) do
      if not seen[channel] then return false end
    end
    return true
  end

  local function input_positions(node, layout)
    local positions = layouts[layout]
    for pod in node:iterate_params("Format") do
      local parsed = pod:parse()
      local format = parsed and parsed.properties
      -- The converter negotiates the stream rate separately from the graph
      -- rate passed to LADSPA. The renderer verifies its supported graph rates.
      local rate = format and fixed(format.rate)
      if type(rate) == "number" and rate > 0 and fixed(format.mediaSubtype) == "raw"
          and fixed(format.channels) == #positions and type(format.position) == "table"
          and #format.position == #positions then
        local seen = {}
        for _, channel in ipairs(format.position) do seen[channel] = true end
        if has_positions(seen, positions) then return positions end
        if layout == "5.1" and has_positions(seen, side_channels_51) then return side_channels_51 end
      end
    end
  end

  local function build_graph(layout, input, instance, curve)
    local positions = layouts[layout]
    local label = layout == "5.1" and "logilux_surround_51_voicing" or "logilux_surround_71_voicing"
    local name = label .. "_" .. instance
    local left, right = name .. "_left_eq", name .. "_right_eq"
    local plugin = "liblogilux_pipewire_dsp"
    local controls, inputs, levels = {}, {}, {}
    for index, key in ipairs(eq_names) do controls[key] = curve.gains[index] end
    for index = 1, #positions do levels[level_names[index]] = curve.levels[index] end
    levels.Room = curve.room
    -- Both 5.1 masks use the same DSP ports for the surround pair.
    for index, channel in ipairs(positions) do inputs[index] = name .. ":" .. channel end
    return Json.Object {
      nodes = Json.Array {
        Json.Object { type = "ladspa", name = name, label = label, plugin = plugin, control = Json.Object(levels) },
        Json.Object { type = "ladspa", name = left, label = "logilux_equalizer",
          plugin = plugin, control = Json.Object(controls) },
        Json.Object { type = "ladspa", name = right, label = "logilux_equalizer",
          plugin = plugin, control = Json.Object(controls) },
      },
      links = Json.Array {
        Json.Object { output = name .. ":Left", input = left .. ":In" },
        Json.Object { output = name .. ":Right", input = right .. ":In" },
      },
      inputs = Json.Array(inputs),
      outputs = Json.Array { left .. ":Out", right .. ":Out" },
      ["inputs.audio.position"] = Json.Array(input),
      ["outputs.audio.position"] = Json.Array { "FL", "FR" },
    }:get_data()
  end

  local function set_graph(node, instance, graph)
    -- Reserve a separate range from EQ and microphone leases.
    local order = -536870912 - tonumber(instance:sub(1, 7), 16)
    node:set_params("Props", Pod.Object {
      "Spa:Pod:Object:Param:Props", "Props",
      params = Pod.Struct { "audioconvert.filter-graph." .. order, graph or Pod.None() },
    })
  end

  local function read_curve(props)
    local raw = props["logilux.surround.curve"]
    if not raw or #raw > 1024 then return nil end
    local object = Json.Raw(raw)
    if not object:is_object() then return nil end
    local curve = object:parse()
    if not valid_instance(curve.revision) or type(curve.gains) ~= "table"
        or #curve.gains ~= #eq_names then return nil end
    for _, gain in ipairs(curve.gains) do
      if type(gain) ~= "number" or not (gain >= -12 and gain <= 12) then return nil end
    end
    if type(curve.levels) ~= "table" or #curve.levels ~= #level_names then return nil end
    for _, level in ipairs(curve.levels) do
      if type(level) ~= "number" or not (level >= 0 and level <= 11) or level % 1 ~= 0 then return nil end
    end
    if type(curve.room) ~= "number" or not (curve.room >= 0 and curve.room <= 2) or curve.room % 1 ~= 0 then return nil end
    return curve
  end

  local function curve_controls(lease)
    local label = lease.layout == "5.1" and "logilux_surround_51_voicing" or "logilux_surround_71_voicing"
    local controls = {}
    local name = label .. "_" .. lease.instance
    controls[name .. ":Room"] = lease.curve.room
    for index = 1, #layouts[lease.layout] do
      controls[name .. ":" .. level_names[index]] = lease.curve.levels[index]
    end
    for _, side in ipairs({ "left", "right" }) do
      local prefix = label .. "_" .. lease.instance .. "_" .. side .. "_eq:"
      for index, key in ipairs(eq_names) do controls[prefix .. key] = lease.curve.gains[index] end
    end
    return controls
  end

  local function write_curve(node, controls)
    local values = {}
    for key, gain in pairs(controls) do
      values[#values + 1] = key
      values[#values + 1] = Pod.Float(gain)
    end
    node:set_params("Props", Pod.Object {
      "Spa:Pod:Object:Param:Props", "Props", params = Pod.Struct(values),
    })
  end

  local function graph_readback(node, controls)
    local expected_count = 0
    for _ in pairs(controls) do expected_count = expected_count + 1 end
    for pod in node:iterate_params("Props") do
      local parsed = pod:parse()
      local params = parsed and parsed.properties and parsed.properties.params
      if type(params) == "table" then
        local found, seen, verified = 0, {}, true
        for index = 1, #params, 2 do
          local name = params[index]
          local expected = controls[name]
          if expected ~= nil and not seen[name] then
            seen[name] = true
            found = found + 1
            local value = fixed(params[index + 1])
            verified = verified and type(value) == "number" and math.abs(value - expected) < 0.0001
          end
        end
        if found == expected_count then return true, verified end
      end
    end
    return false, false
  end

  local function find_sink(serial, name)
    return sinks:lookup {
      Constraint { "object.serial", "=", serial, type = "pw-global" },
      Constraint { "node.name", "=", name, type = "pw-global" },
    }
  end

  local function sink_rate(sink)
    for pod in sink:iterate_params("Format") do
      local parsed = pod:parse()
      local format = parsed and parsed.properties
      local rate = format and fixed(format.rate)
      if type(rate) == "number" and rate > 0 and fixed(format.mediaSubtype) == "raw" then
        return rate
      end
    end
  end

  local function program_graph(node, serial, positions, rate)
    set_graph(node, lease.instance, build_graph(lease.layout, positions, lease.instance, lease.curve))
    programmed[serial] = lease.curve.revision
    graph_formats[serial] = { positions = positions, rate = rate }
  end

  local function report_attachment(state, revision)
    if receipt.state ~= state or receipt.revision ~= revision then
      marker:set(0, receipt.key, nil, state and state .. ":" .. receipt.target .. ":" .. revision or nil)
      receipt.state = state
      receipt.revision = revision
    end
  end

  local function claim(client)
    local props = client.properties
    local owner = props["object.serial"]
    local serial, name = props["logilux.surround.serial"], props["logilux.surround.sink"]
    local instance, layout = props["logilux.surround.instance"], props["logilux.surround.layout"]
    local request = props["logilux.surround.request"]
    local challenge = props["logilux.surround.challenge"]
    local curve = read_curve(props)
    if lease or receipt or not owner or (next(applied) and prior ~= owner)
        or not valid_serial(serial) or not valid_endpoint(name)
        or not valid_instance(instance) or not valid_instance(request) or not valid_instance(challenge)
        or not layouts[layout] or not curve
        or not find_sink(serial, name) then
      return
    end
    lease = {
      owner = owner, sink = serial, name = name, instance = instance,
      layout = layout, curve = curve,
      confirmed_revision = curve.revision,
    }
    lease.controls = curve_controls(lease)
    if not save() then
      lease = nil
      return
    end
    receipt = {
      key = "logilux.surround." .. request,
      target = instance .. ":" .. serial .. ":" .. layout .. ":" .. challenge,
    }
    report_attachment("ready", curve.revision)
  end

  local schedule
  local function reconcile()
    local sink = lease and find_sink(lease.sink, lease.name)
    if lease and not sink then
      lease = nil
      save()
    end
    local target_id = sink and sink["bound-id"]
    local rate = sink and sink_rate(sink)
    local destinations = {}
    for link in links:iterate { type = "link" } do
      local source = tonumber(link.properties["link.output.node"])
      local target = tonumber(link.properties["link.input.node"])
      if source and target then
        if destinations[source] and destinations[source] ~= target then
          destinations[source] = -1
        else
          destinations[source] = target
        end
      end
    end
    local eligible, attached, verified = false, false, true
    for node in streams:iterate { type = "node" } do
      local serial = node.properties["object.serial"]
      local destination = destinations[node["bound-id"]]
      local positions = target_id and destination == target_id
          and input_positions(node, lease.layout)
      local graph_matches, curve_matches = false, false
      if positions then eligible = true end
      if positions and applied[serial] == lease.instance then
        local previous = graph_formats[serial]
        if previous and (positions ~= previous.positions
            or rate and previous.rate and rate ~= previous.rate) then
          -- A renegotiated converter can keep processing while its controls
          -- disappear from readback. Reinstall this lease for the new format.
          program_graph(node, serial, positions, rate)
        else
          graph_matches, curve_matches = graph_readback(node, lease.controls)
          if graph_matches and (not previous or rate and not previous.rate) then
            graph_formats[serial] = { positions = positions, rate = rate }
          end
        end
      end
      if recovering[serial] and positions then
        recovering[serial] = nil
        if applied[serial] == lease.instance and not graph_matches then
          applied[serial] = nil
        end
      end
      attached = attached or graph_matches
      verified = verified and (not positions or curve_matches)
      -- When WirePlumber restarts it may need to restore the playback links.
      -- The same owner can keep its existing graph until the route is known.
      local awaiting_route = recovering[serial] and lease and applied[serial] == lease.instance
          and not destination
      if positions and not applied[serial] then
        applied[serial] = lease.instance
        if save() then
          program_graph(node, serial, positions, rate)
        else
          applied[serial] = nil
        end
      elseif applied[serial] and not removing[serial] and not awaiting_route
          and (not positions or applied[serial] ~= lease.instance) then
        removing[serial] = true
        set_graph(node, applied[serial])
        Core.sync(function (err)
          removing[serial] = nil
          if not err then
            applied[serial] = nil
            programmed[serial] = nil
            graph_formats[serial] = nil
            recovering[serial] = nil
            save()
            schedule()
          end
        end)
      elseif graph_matches and not curve_matches and programmed[serial] ~= lease.curve.revision then
        programmed[serial] = lease.curve.revision
        write_curve(node, lease.controls)
      end
    end
    if lease then
      local gains_verified = attached and verified
      if gains_verified then lease.confirmed_revision = lease.curve.revision end
      -- With no eligible streams and no graph left to remove, acknowledge
      -- the requested revision as ready. It still has no audio readback.
      local no_graph = not eligible and not next(applied)
      report_attachment(gains_verified and "attached" or "ready",
          no_graph and lease.curve.revision or lease.confirmed_revision)
    elseif receipt and not next(applied) then
      report_attachment(nil)
      receipt = nil
    elseif receipt then
      report_attachment("ready", receipt.revision)
    end
  end

  schedule = function ()
    if not ready or scheduled or (not lease and not receipt and not next(applied)) then return end
    scheduled = true
    Core.sync(function (err)
      scheduled = false
      if not err then reconcile() end
    end)
  end

  local function initial_inventory()
    installed = installed + 1
    if installed ~= 4 then return end
    local present = {}
    for node in streams:iterate { type = "node" } do
      present[node.properties["object.serial"]] = true
    end
    for serial, instance in pairs(applied) do
      if not present[serial] or not valid_instance(instance) then
        applied[serial] = nil
        recovering[serial] = nil
      end
    end
    Core.sync(function (err)
      if err then return end
      if not save() then return end
      marker:activate(Features.ALL, function (_, activation_error)
        if activation_error then return end
        if prior and prior ~= "" then
          local client = clients:lookup {
            Constraint { "object.serial", "=", prior, type = "pw-global" },
          }
          if client then claim(client) end
        elseif not next(applied) then
          for client in clients:iterate { type = "client" } do claim(client) end
        end
        prior = nil
        ready = save()
        schedule()
      end)
    end)
  end

  links:connect("object-added", schedule)
  links:connect("object-removed", schedule)
  sinks:connect("object-removed", schedule)
  sinks:connect("object-added", function (_, node)
    node:connect("params-changed", function (_, param)
      if param == "Format" and lease and node.properties["object.serial"] == lease.sink then
        schedule()
      end
    end)
    schedule()
  end)
  streams:connect("object-added", function (_, node)
    node:connect("params-changed", function (_, param)
      if param == "Format" or param == "Props" and applied[node.properties["object.serial"]] then
        schedule()
      end
    end)
    schedule()
  end)
  streams:connect("object-removed", function (_, node)
    local serial = node.properties["object.serial"]
    if applied[serial] then
      applied[serial] = nil
      programmed[serial] = nil
      graph_formats[serial] = nil
      recovering[serial] = nil
      save()
      schedule()
    end
  end)
  clients:connect("object-added", function (_, client)
    client:connect("notify::properties", function ()
      if not lease or client.properties["object.serial"] ~= lease.owner then return end
      local curve = read_curve(client.properties)
      if curve and curve.revision ~= lease.curve.revision then
        lease.curve = curve
        lease.controls = curve_controls(lease)
        schedule()
      end
    end)
    if ready then claim(client) end
    schedule()
  end)
  clients:connect("object-removed", function (_, client)
    if lease and client.properties["object.serial"] == lease.owner then
      lease = nil
      save()
      schedule()
    end
  end)

  logilux_surround_component = { streams, sinks, links, clients }
  for _, manager in ipairs(logilux_surround_component) do
    manager:connect("installed", initial_inventory)
    manager:activate()
  end
  logilux_surround_component[5] = marker
end
