-- SPDX-License-Identifier: GPL-3.0-or-later
-- Loaded only by the private test runner for its synthetic ALSA file sink.
local name = "logilux_qa_alsa_surround"
local config = Conf.get_section_as_json("logilux.qa.surround"):to_string()
local clients = ObjectManager { Interest { type = "client" } }
local nodes = ObjectManager { Interest {
  type = "node",
  Constraint { "node.name", "=", name, type = "pw-global" },
} }
local hardware_id
local frontend_ready = false
local module

local function hide_backend(client)
  if frontend_ready and not client.properties["wireplumber.daemon"] then
    client:update_permissions { [hardware_id] = Perm.NONE }
  end
end

clients:connect("object-added", function (_, client)
  hide_backend(client)
end)

-- ObjectManager enumerates sinks that survived a policy restart and new sinks.
nodes:connect("object-added", function (_, node)
  local props = node.properties
  if props["api.alsa.path"] == "logiluxqa" and props["factory.name"] == "api.alsa.pcm.sink" then
    if module then return end
    hardware_id = node["bound-id"]
    local serial = assert(props["object.serial"]:match("^[1-9][0-9]*$"))
    local args = config:gsub("LOGILUX_QA_BACKEND_SERIAL", serial)
    module = LocalModule("libpipewire-module-filter-chain", args, {})
  elseif module and props["node.link-group"] == "logilux-qa-surround" then
    frontend_ready = true
    for client in clients:iterate { type = "client" } do
      hide_backend(client)
    end
  end
end)

clients:activate()
nodes:activate()
logilux_surround_qa = { clients, nodes }
