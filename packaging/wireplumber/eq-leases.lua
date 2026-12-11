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

local function valid_sink(sink)
  return type(sink) == "string" and #sink > 0 and #sink <= 1024
      and not sink:find("%c") and not sink:match("^logilux_headphones_")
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
    records[serial] = Json.Object { sink = lease.sink, instance = lease.instance }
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
}
local client_manager = ObjectManager {
  Interest {
    type = "client",
    Constraint { "logilux.eq.instance", "+", type = "pw" },
  },
}
-- Keep the managers and marker alive for the life of this component.
logilux_eq_component = { node_manager, client_manager }

node_manager:connect("object-added", function (_, node)
  local serial = node.properties["object.serial"]
  if serial then
    nodes[serial] = node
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
  local serial = props["logilux.eq.serial"]
  local instance = props["logilux.eq.instance"]
  local sink = props["logilux.eq.sink"]
  if not owner or not valid_serial(serial) or not valid_instance(instance)
      or not valid_sink(sink) or journal[serial] or owners[owner] then
    return
  end
  local node = nodes[serial]
  if not node or node.properties["node.name"] ~= sink then
    return
  end
  local lease = { sink = sink, instance = instance }
  journal[serial] = lease
  if not save() then
    journal[serial] = nil
    return
  end
  owners[owner] = serial
  local graph = Json.Object {
    nodes = Json.Array { Json.Object {
      type = "ladspa",
      name = "logilux_equalizer_" .. instance,
      label = "logilux_equalizer",
      plugin = "liblogilux_pipewire_dsp",
    } },
  }
  write_graph(node, instance, graph:get_data())
  log:info(client, "registered EQ lease")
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
  if node then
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
        and lease.sink == node.properties["node.name"] then
      write_graph(node, lease.instance)
    end
  end
  Core.sync(function ()
    journal = {}
    if save() then
      local marker = ImplMetadata("logilux-in-place-eq-v1")
      logilux_eq_component[3] = marker
      client_manager:activate()
      marker:activate(Features.ALL)
      log:info("Logilux EQ lease policy loaded")
    end
  end)
end)
node_manager:activate()
