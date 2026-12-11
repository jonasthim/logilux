-- SPDX-License-Identifier: GPL-3.0-or-later
-- Loaded only by the private test runner for its synthetic ALSA file sink.
local name = "logilux_qa_alsa_surround"
local config = Conf.get_section_as_json("logilux.qa.surround")
local transparent = config:parse()["capture.props"]["media.class"] == "Audio/Sink/Filter"
local clients = ObjectManager { Interest { type = "client" } }
local nodes = ObjectManager {
  Interest { type = "node", Constraint { "node.name", "=", name, type = "pw-global" } },
  Interest {
    type = "node",
    Constraint { "node.name", "=", "logilux_qa_surround_filter", type = "pw-global" },
  },
}
local hardware_id
local frontend_ready = false
local retiring = false
local module

local function hide_backend(client)
  if not transparent and frontend_ready and not retiring and not client.properties["wireplumber.daemon"] then
    client:update_permissions { [hardware_id] = Perm.NONE }
  end
end

clients:connect("object-added", function (_, client)
  hide_backend(client)
end)

-- ObjectManager enumerates sinks that survived a policy restart and new sinks.
nodes:connect("object-added", function (_, node)
  if retiring then return end
  local props = node.properties
  if props["api.alsa.path"] == "logiluxqa" and props["factory.name"] == "api.alsa.pcm.sink" then
    if module then return end
    hardware_id = node["bound-id"]
    local serial = assert(props["object.serial"]:match("^[1-9][0-9]*$"))
    local args = config:to_string():gsub("LOGILUX_QA_BACKEND_SERIAL", serial)
    module = LocalModule("libpipewire-module-filter-chain", args, {})
  elseif module and props["node.link-group"] == "logilux-qa-surround" then
    frontend_ready = true
    for client in clients:iterate { type = "client" } do
      hide_backend(client)
    end
  end
end)

local metadata = ObjectManager { Interest {
  type = "metadata",
  Constraint { "metadata.name", "=", "default" },
} }
metadata:connect("object-added", function (_, proxy)
  proxy:connect("changed", function (_, subject, key, _, value)
    if subject ~= 0 or key ~= "logilux.qa.retire" or value ~= "true" or not frontend_ready or retiring then
      return
    end
    retiring = true
    if not transparent then
      -- Restore access for the unrestricted player in this private server.
      for client in clients:iterate { type = "client" } do
        local props = client.properties
        if props["application.name"] == "pacat" and props["pipewire.access.effective"] == "unrestricted" then
          client:update_permissions { [hardware_id] = Perm.ALL }
        end
      end
    end
    Core.sync(function ()
      module = nil
      collectgarbage("collect")
    end)
  end)
end)

clients:activate()
nodes:activate()
metadata:activate()
logilux_surround_qa = { clients, nodes, metadata }
