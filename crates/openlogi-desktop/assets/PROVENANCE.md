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
The device card uses `front_core.png`. The Buttons editor uses `side_core.png` with the six assignment markers from `core_metadata.json`. A HID++ device whose probe lacks model information can still use the base render when its name matches the catalog entry exactly (case-insensitive).

The Lift uses the official `v1/devices/mx_vertical_mini/` manifest, front renders and right/left metadata. Each file is verified against the mirror index. The four button markers come from the matching hand’s `device_buttons_image`.
