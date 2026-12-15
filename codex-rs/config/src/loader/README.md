# `codex-config` loader

This module loads the layers of `config.toml` (built-in defaults, system, cloud-managed, user,
project, command-line overrides and managed config) into a `ConfigLayerStack`, which gives:

- the merged effective TOML config;
- for each key, the layer it came from;
- for each layer, a version fingerprint, by which conflicting writes are detected.

## Public surface

- `codex_config::loader::load_config_layers_state(fs, codex_home, cwd, cli_overrides, options, thread_config_loader) -> io::Result<ConfigLayerStack>`
- `codex_config::ConfigLayerStack`
  - `effective_config() -> toml::Value`
  - `origins() -> HashMap<String, ConfigLayerMetadata>`
  - `layers_high_to_low() -> impl Iterator<Item = &ConfigLayerEntry>`: the enabled layers;
    `all_layers_high_to_low()` gives the disabled ones too
  - `with_user_config(config_toml, user_config) -> io::Result<ConfigLayerStack>`
- `codex_config::ConfigLayerEntry`: one layer's `name` (its `ConfigLayerSource`), `config`,
  `version` and `disabled_reason`
- `codex_config::ConfigLoadOptions`: `loader_overrides`, `strict_config`, `cloud_config_bundle`
- `codex_config::LoaderOverrides`: other paths for the config files, the profile to load, and
  switches that skip the user or project config
- `codex_config::merge_toml_values(base, overlay)`

## Layers

From highest precedence to lowest, by `ConfigLayerSource`:

| Layer                             | Source                                                             |
| --------------------------------- | ------------------------------------------------------------------ |
| `LegacyManagedConfigTomlFromMdm`  | `managed_config.toml` delivered by MDM (macOS)                     |
| `LegacyManagedConfigTomlFromFile` | `managed_config.toml` (`/etc/codex/managed_config.toml` on Unix)   |
| `SessionFlags`                    | Command-line overrides, applied as dotted-path TOML writes         |
| `Project`                         | `.codex/config.toml`, from the project root down to `cwd`          |
| `User` with a profile             | `$CODEX_HOME/<PROFILE>.config.toml`                                |
| `User`                            | `$CODEX_HOME/config.toml`                                          |
| `EnterpriseManaged`               | Layers of the cloud config bundle                                  |
| `System`                          | `/etc/codex/config.toml`                                           |
| `PackagedDefaults`                | The built-in defaults, or `LoaderOverrides::packaged_defaults_path` |

Layers supplied by `thread_config_loader` are inserted at the precedence of their
`ConfigLayerSource`.

A project layer of an untrusted project is loaded with a `disabled_reason`. Only
`all_layers_high_to_low()` and `all_layers_low_to_high()` return such a layer;
`effective_config()` and `origins()` leave it out.

Project-root discovery and project trust read the layers that are not project layers, the two
managed ones included.

## Usage

```rust
use codex_config::LoaderOverrides;
use codex_config::NoopThreadConfigLoader;
use codex_config::loader::load_config_layers_state;
use codex_exec_server::LOCAL_FS;
use codex_utils_absolute_path::AbsolutePathBuf;
use toml::Value as TomlValue;

let cli_overrides: Vec<(String, TomlValue)> = Vec::new();
let cwd = AbsolutePathBuf::current_dir()?;
let layers = load_config_layers_state(
    LOCAL_FS.as_ref(),
    &codex_home,
    Some(cwd),
    &cli_overrides,
    LoaderOverrides::default(),
    &NoopThreadConfigLoader,
).await?;

let effective = layers.effective_config();
let origins = layers.origins();
let layers_for_ui = layers.all_layers_high_to_low().collect::<Vec<_>>();
```
