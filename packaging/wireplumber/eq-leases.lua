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

client_manager:connect("object-added", function (_, client)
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
    if values.control_version ~= 1 then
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
  local graph = Json.Object {
    nodes = Json.Array { Json.Object {
      type = "ladspa",
      name = label .. "_" .. instance,
      label = label,
      plugin = "liblogilux_pipewire_dsp",
      control = controls,
    } },
  }
  if microphone then
    lease.pending_graph = graph:get_data()
    attach_microphone(node)
  else
    write_graph(node, instance, graph:get_data())
  end
  log:info(client, "registered Logilux effect lease")
end)

client_manager:connect("object-removed", function (_, client)
  local owner = client.properties["object.serial"]
  local serial = owners[owner]
  if not serial then
    return
  end
  owners[owner] = nil
  local lease = journal[serial]
  local node = nodes[serial]
  if node and not lease.pending_graph then
    write_graph(node, lease.instance)
  end
  Core.sync(function ()
    journal[serial] = nil
    save()
  end)
end)

node_manager:connect("installed", function ()
  for serial, lease in pairs(journal) do
    local node = nodes[serial]
    if node and type(lease) == "table" and valid_instance(lease.instance)
        and lease.sink == node.properties["node.name"]
        and (lease.class or "Audio/Sink") == node.properties["media.class"] then
      write_graph(node, lease.instance)
    end
  end
  Core.sync(function ()
    journal = {}
    if save() then
      local marker = ImplMetadata("logilux-in-place-eq-v1")
      logilux_eq_component[3] = marker
      local microphone = ImplMetadata("logilux-in-place-mic-v1")
      logilux_eq_component[4] = microphone
      client_manager:activate()
      marker:activate(Features.ALL)
      microphone:activate(Features.ALL)
      log:info("Logilux EQ lease policy loaded")
    end
  end)
end)
node_manager:activate()
