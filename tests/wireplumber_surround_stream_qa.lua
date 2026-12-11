-- SPDX-License-Identifier: GPL-3.0-or-later
-- Private fixture. Attach to a playback adapter only while it feeds the chosen file sink.
local graph = Conf.get_section_as_json("logilux.qa.surround-stream")
local positions = graph:parse()["inputs.audio.position"]
local state = State("logilux-surround-stream-qa")
local cookie = tostring(Core.get_info().cookie)
local saved = state:load()
local previous_owner = saved.cookie == cookie and saved.owner or nil
local remembered = saved.cookie == cookie and saved.graphs and Json.Raw(saved.graphs)
local applied = remembered and remembered:is_object() and remembered:parse() or {}
local removing = {}
local lease
local installed = 0
local ready = false
local scheduled = false
local streams = ObjectManager { Interest {
  type = "node",
  Constraint { "media.class", "=", "Stream/Output/Audio", type = "pw-global" },
  Constraint { "library.name", "=", "audioconvert/libspa-audioconvert", type = "pw" },
} }
local sinks = ObjectManager { Interest {
  type = "node",
  Constraint { "node.name", "=", "logilux_qa_alsa_surround", type = "pw-global" },
  Constraint { "api.alsa.path", "=", "logiluxqa", type = "pw" },
} }
local links = ObjectManager { Interest { type = "link" } }
local clients = ObjectManager { Interest {
  type = "client",
  Constraint { "logilux.qa.filter-lease", "#", "surround:*", type = "pw" },
} }

local function valid_instance(value)
  return type(value) == "string" and #value == 32 and value:match("^[0-9a-f]+$")
end

local function save()
  return state:save {
    cookie = cookie,
    owner = lease and lease.owner or previous_owner or "",
    graphs = Json.Object(applied):get_data(),
  }
end

local function fixed(value)
  if type(value) ~= "table" then return value end
  for _, candidate in ipairs(value) do
    if candidate ~= value[1] then return nil end
  end
  return value[1]
end

local function supported_format(node)
  for param in node:iterate_params("Format") do
    local parsed = param:parse()
    local format = parsed and parsed.properties
    if format and fixed(format.mediaSubtype) == "raw" and fixed(format.rate) == 48000
        and fixed(format.channels) == #positions and type(format.position) == "table"
        and #format.position == #positions then
      local seen = {}
      for _, channel in ipairs(format.position) do seen[channel] = true end
      for _, channel in ipairs(positions) do
        if not seen[channel] then return false end
      end
      return true
    end
  end
  return false
end

local function write_graph(node, instance, value)
  local order = -536870912 - tonumber(instance:sub(1, 7), 16)
  node:set_params("Props", Pod.Object {
    "Spa:Pod:Object:Param:Props", "Props",
    params = Pod.Struct { "audioconvert.filter-graph." .. order, value or Pod.None() },
  })
end

local function find_sink(serial)
  return sinks:lookup { Constraint { "object.serial", "=", serial, type = "pw-global" } }
end

local function claim(client)
  local owner = client.properties["object.serial"]
  local request = client.properties["logilux.qa.filter-lease"] or ""
  local serial, instance = request:match("^surround:([1-9][0-9]*):([0-9a-f]+)$")
  if lease or not owner or not valid_instance(instance) or not find_sink(serial) then
    return
  end
  lease = { owner = owner, sink = serial, instance = instance }
  if not save() then lease = nil end
end

local schedule
local function reconcile()
  local sink = lease and find_sink(lease.sink)
  if lease and not sink then
    lease = nil
    save()
  end
  local target_id = sink and sink["bound-id"]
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
  for node in streams:iterate { type = "node" } do
    local serial = node.properties["object.serial"]
    local enabled = target_id and destinations[node["bound-id"]] == target_id
        and supported_format(node)
    if enabled and not applied[serial] then
      applied[serial] = lease.instance
      if save() then
        write_graph(node, lease.instance, graph:get_data())
      else
        applied[serial] = nil
      end
    elseif applied[serial] and not removing[serial]
        and (not enabled or applied[serial] ~= lease.instance) then
      -- Keep the journal until PipeWire has processed removal.
      removing[serial] = true
      write_graph(node, applied[serial])
      Core.sync(function (_, err)
        removing[serial] = nil
        if not err then
          applied[serial] = nil
          save()
          schedule()
        end
      end)
    end
  end
end

schedule = function ()
  if not ready or scheduled then return end
  scheduled = true
  Core.sync(function ()
    scheduled = false
    reconcile()
  end)
end

local function initial_inventory()
  installed = installed + 1
  if installed ~= 4 then return end
  for node in streams:iterate { type = "node" } do
    local instance = applied[node.properties["object.serial"]]
    if valid_instance(instance) then
      write_graph(node, instance)
    end
  end
  Core.sync(function (_, err)
    if err then return end
    applied = {}
    if previous_owner and previous_owner ~= "" then
      local client = clients:lookup {
        Constraint { "object.serial", "=", previous_owner, type = "pw-global" },
      }
      if client then claim(client) end
    else
      for client in clients:iterate { type = "client" } do claim(client) end
    end
    previous_owner = nil
    ready = save()
    schedule()
  end)
end

for _, manager in ipairs({sinks, links}) do
  manager:connect("object-added", schedule)
  manager:connect("object-removed", schedule)
end
streams:connect("object-added", function (_, node)
  node:connect("params-changed", function (_, param)
    if param == "Format" then schedule() end
  end)
  schedule()
end)
streams:connect("object-removed", function (_, node)
  local serial = node.properties["object.serial"]
  if applied[serial] then
    applied[serial] = nil
    save()
  end
end)
clients:connect("object-added", function (_, client)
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

logilux_surround_stream_qa = { streams, sinks, links, clients }
for _, manager in ipairs(logilux_surround_stream_qa) do
  manager:connect("installed", initial_inventory)
  manager:activate()
end
