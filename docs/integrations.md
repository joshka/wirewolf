# Integrations

wirewolf works with Prometheus, Grafana, and Home Assistant. For anything else, use the
[API](api.md) or a [webhook](notifications.md#slack-discord-and-others).

## Prometheus

For Grafana or alerting, point Prometheus at `/api/v1/metrics`:

```yaml
scrape_configs:
  - job_name: wirewolf
    metrics_path: /api/v1/metrics
    static_configs:
      - targets: ["wirewolf.lan:7465"]
```

`wirewolf_verdict{severity="down"} == 1` is "the network is down", and
`wirewolf_incident_open == 1` is "an incident is open". The [API](api.md#prometheus-metrics-17) lists every metric. With
`auth.require_for_reads` on, Prometheus can't scrape it, because it can't sign in; leave reads
open on your LAN, or scrape through a proxy that signs in.

## Home Assistant

To react to incidents, use a [webhook](notifications.md#slack-discord-and-others). To show the current state, a REST sensor turns the verdict into
an entity you can show on a dashboard or use in automations:

```yaml
rest:
  - resource: http://wirewolf.lan:7465/api/v1/now
    scan_interval: 30
    sensor:
      - name: Network verdict
        value_template: "{{ value_json.verdict.severity }}"
        json_attributes_path: "$.verdict"
        json_attributes: [headline, blame, confidence, fix_hint]
      - name: Gateway latency
        unit_of_measurement: ms
        value_template: "{{ (value_json.hops | selectattr('id', 'eq', 'gateway') | first).metrics.rtt_ms }}"
```

`/api/v1/now` answers `204` until the first probe cycle finishes, which the sensor shows as
unavailable for a moment after a restart.
