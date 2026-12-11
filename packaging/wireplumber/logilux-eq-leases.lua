-- SPDX-License-Identifier: GPL-3.0-or-later
-- Run inside the node filter-graph policy, using its shared rule allocator.
do
  local lease_log = Log.open_topic("logilux-eq")
  logilux_eq_clients = ObjectManager {
    Interest {
      type = "client",
      Constraint { "logilux.eq.instance", "+", type = "pw" },
    },
  }
  local clients = logilux_eq_clients
  local leases_by_client = {}
  local occupied_sinks = {}

  clients:connect("object-added", function (_, client)
    local props = client.properties
    local owner = props["object.serial"]
    local instance = props["logilux.eq.instance"]
    local target = props["logilux.eq.serial"]
    local sink = props["logilux.eq.sink"]
    if instance then
      lease_log:debug(client, "processing EQ lease request")
    end
    if not owner or leases_by_client[owner] or not instance or #instance ~= 32
        or not instance:match("^[0-9a-f]+$") or not target or #target > 20
        or not target:match("^[1-9][0-9]*$") or occupied_sinks[target]
        or not sink or #sink == 0 or #sink > 1024 or sink:match("^[!~]") then
      return
    end

    -- The request can identify the sink and graph. The library, descriptor,
    -- graph topology, and initial Flat curve are set by the policy.
    local rule = Json.Object {
      matches = Json.Array { Json.Object {
        ["object.serial"] = target,
        ["node.name"] = sink,
        ["media.class"] = "Audio/Sink",
      } },
      conditions = Json.Array { Json.Object {
        matches = Json.Array { Json.Object {
          ["object.serial"] = owner,
          ["logilux.eq.instance"] = instance,
        } },
      } },
      actions = Json.Object {
        ["create-filter-graph"] = Json.Array { Json.Object {
          nodes = Json.Array { Json.Object {
            type = "ladspa",
            name = "logilux_equalizer_" .. instance,
            label = "logilux_equalizer",
            plugin = "liblogilux_pipewire_dsp",
          } },
        } },
      },
    }
    local id = filter_graph_dr:add_json_rule(rule)
    if id ~= 4294967295 then
      leases_by_client[owner] = { id = id, sink = target }
      occupied_sinks[target] = owner
      lease_log:info(client, "registered EQ lease")
    end
  end)

  clients:connect("object-removed", function (_, client)
    local owner = client.properties["object.serial"]
    local lease = leases_by_client[owner]
    if lease then
      filter_graph_dr:remove_rule(lease.id)
      leases_by_client[owner] = nil
      occupied_sinks[lease.sink] = nil
    end
  end)

  clients:activate()
  logilux_eq_policy = ImplMetadata("logilux-in-place-eq-v1")
  logilux_eq_policy:activate(Features.ALL)
  lease_log:info("Logilux EQ lease policy loaded")
end
