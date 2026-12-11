-- SPDX-License-Identifier: GPL-3.0-or-later
-- Private fixture. Attach to a playback adapter only while it feeds the chosen file sink.
local graph = Conf.get_section_as_json("logilux.qa.surround-stream")
local positions = graph:parse()["inputs.audio.position"]
local order = "audioconvert.filter-graph.-268435455"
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
local metadata = ObjectManager { Interest {
  type = "metadata",
  Constraint { "metadata.name", "=", "default" },
} }
local selected
local applied = {}
local scheduled = false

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

local function write_graph(node, value)
  node:set_params("Props", Pod.Object {
    "Spa:Pod:Object:Param:Props", "Props",
    params = Pod.Struct { order, value or Pod.None() },
  })
end

local function reconcile()
  local sink = selected and sinks:lookup {
    Constraint { "object.serial", "=", selected, type = "pw-global" },
  }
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
      write_graph(node, graph:get_data())
      applied[serial] = true
    elseif not enabled and applied[serial] then
      write_graph(node)
      applied[serial] = nil
    end
  end
end

local function schedule()
  if scheduled then return end
  scheduled = true
  Core.sync(function ()
    scheduled = false
    reconcile()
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
  applied[node.properties["object.serial"]] = nil
end)
metadata:connect("object-added", function (_, proxy)
  proxy:connect("changed", function (_, subject, key, _, value)
    if subject == 0 and key == "logilux.qa.surround-target" then
      selected = type(value) == "string" and value:match("^[1-9][0-9]*$")
      schedule()
    end
  end)
end)

logilux_surround_stream_qa = { streams, sinks, links, metadata }
streams:activate()
sinks:activate()
links:activate()
metadata:activate()
