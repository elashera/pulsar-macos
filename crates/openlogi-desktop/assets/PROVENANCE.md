# Pulsar local device assets

These files are vendored locally so Pulsar can render the MX Master 3S mouse model and button hotspots without remote asset downloads.

## Origin
- Source host: `https://assets.openlogi.org/`
- Depot: `v1/devices/mx_master_3s/`
- Retrieved for local bundling into `Pulsar.app`

## Included files
- `index.json`
- `mx_master_3s/manifest.json`
- `mx_master_3s/core_metadata.json`
- `mx_master_3s/front_core.png`
- `mx_master_3s/side_core.png`

## Why these files
They are the minimum local snapshot needed for the MX Master 3S device card/buttons view to resolve a real bundled render and hotspot metadata instead of the synthetic silhouette fallback.
