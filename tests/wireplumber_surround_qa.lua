-- SPDX-License-Identifier: GPL-3.0-or-later
-- Loaded only by the private test runner for its synthetic ALSA file sink.
local name = "logilux_qa_alsa_surround"
local config = Conf.get_section_as_json("logilux.qa.surround")
local settings = config:parse()
local transparent = settings["capture.props"]["media.class"] == "Audio/Sink/Filter"
local external_owner = settings["logilux.qa.external-owner"] == true
local clients = ObjectManager { Interest { type = "client" } }
local nodes = ObjectManager {
  Interest { type = "node", Constraint { "node.name", "=", name, type = "pw-global" } },
  Interest {
    type = "node",
    Constraint { "node.name", "=", "logilux_qa_surround_filter", type = "pw-global" },
  },
}
local hardware_id
local frontend
local retiring = false
local module

local function hide_backend(client)
  local props = client.properties
  if not transparent and hardware_id and frontend and not retiring
      and not props["wireplumber.daemon"]
      and tonumber(frontend.properties["client.id"]) ~= client["bound-id"] then
    client:update_permissions { [hardware_id] = Perm.NONE }
  end
end

local function restore_player_access()
  -- Restore access only for the unrestricted player in this private fixture.
  for client in clients:iterate { type = "client" } do
    local props = client.properties
    if props["application.name"] == "pacat" and props["pipewire.access.effective"] == "unrestricted" then
      client:update_permissions { [hardware_id] = Perm.ALL }
    end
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
    hardware_id = node["bound-id"]
    if not external_owner and not module then
      local serial = assert(props["object.serial"]:match("^[1-9][0-9]*$"))
      local args = config:to_string():gsub("LOGILUX_QA_BACKEND_SERIAL", serial)
      module = LocalModule("libpipewire-module-filter-chain", args, {})
    end
  elseif (module or external_owner) and props["node.link-group"] == "logilux-qa-surround" then
    frontend = node
  end
  if hardware_id and frontend then
    for client in clients:iterate { type = "client" } do
      hide_backend(client)
    end
  end
end)

nodes:connect("object-removed", function (_, node)
  if external_owner and node == frontend then
    frontend = nil
    restore_player_access()
  end
end)

local metadata = ObjectManager { Interest {
  type = "metadata",
  Constraint { "metadata.name", "=", "default" },
} }
-- When the graph owner survives a policy restart, the saved default may be
-- known before its metadata is restored. Keep that headset ahead of fallback.
if external_owner and State("default-nodes"):load()["default.configured.audio.sink"] == name then
  local linking = require("linking-utils")
  SimpleEventHook {
    name = "logilux-qa/restore-surround-default",
    after = { "linking/find-defined-target", "linking/find-filter-target",
              "linking/find-media-role-target", "linking/find-media-role-sink-target" },
    before = "linking/find-default-target",
    interests = { EventInterest { Constraint { "event.type", "=", "select-target" } } },
    execute = function (event)
      local _, items, stream, props, flags, target = linking:unwrap_select_target_event(event)
      if target or not frontend or props["media.class"] ~= "Stream/Output/Audio"
          or props["node.link-group"] == "logilux-qa-surround" or props["target.object"] then
        return
      end
      local defaults = metadata:lookup { type = "metadata" }
      if defaults and defaults:find(0, "default.configured.audio.sink") then return end
      local selected = items:lookup {
        type = "SiLinkable",
        Constraint { "node.id", "=", tostring(frontend["bound-id"]) },
      }
      if not selected or not linking.canLink(props, selected) then return end
      local compatible, passthrough = linking.checkPassthroughCompatibility(stream, selected)
      if compatible then
        flags.can_passthrough = passthrough
        event:set_data("target", selected)
      end
    end,
  }:register()
end
metadata:connect("object-added", function (_, proxy)
  proxy:connect("changed", function (_, subject, key, _, value)
    if subject ~= 0 or key ~= "logilux.qa.retire" or value ~= "true" or not frontend or retiring then
      return
    end
    retiring = true
    if not transparent then
      restore_player_access()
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
